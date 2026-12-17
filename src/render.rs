use std::{collections::HashMap, fmt::Write, path::Path};
type R<T> = Result<T, String>;
type P = (f64, f64);
struct Entity<'a>(&'a str, Vec<(i32, &'a str)>);
impl Entity<'_> {
    fn s(&self, k: i32) -> &str {
        self.1.iter().find(|f| f.0 == k).map_or("", |x| x.1)
    }
    fn n(&self, k: i32, d: f64) -> f64 {
        self.s(k).parse().unwrap_or(d)
    }
    fn p(&self, k: i32) -> P {
        (self.n(k, 0.), self.n(k + 10, 0.))
    }
    fn vals(&self, k: i32) -> Vec<f64> {
        self.1
            .iter()
            .filter(|x| x.0 == k)
            .map(|x| x.1.parse().unwrap_or(f64::NAN))
            .collect()
    }
}
#[derive(Clone, Copy)]
struct Mat(f64, f64, f64, f64, P);
impl Mat {
    fn v(self, (x, y): P) -> P {
        (self.0 * x + self.2 * y, self.1 * x + self.3 * y)
    }
    fn p(self, p: P) -> P {
        let (x, y) = self.v(p);
        (x + self.4 .0, y + self.4 .1)
    }
}
struct Shape {
    pts: Vec<P>,
    curve: bool,
    color: i32,
    fill: bool,
    text: Option<(String, f64)>,
}
fn parse(raw: &str) -> R<Vec<Shape>> {
    let mut es: Vec<Entity> = vec![];
    let mut lines = raw.lines();
    while let Some(k) = lines.next() {
        let code: i32 = k.trim().parse().map_err(|_| "Нужен текстовый DXF")?;
        let val = lines.next().ok_or("Обрыв DXF")?.trim();
        if code == 0 {
            es.push(Entity(val, vec![]));
            if val == "EOF" {
                break;
            }
        } else if let Some(e) = es.last_mut() {
            e.1.push((code, val))
        }
    }
    if es.last().map(|e| e.0) != Some("EOF") {
        return Err("Нет EOF".into());
    }
    let mut blocks = HashMap::new();
    let mut layers = HashMap::new();
    for (i, e) in es.iter().enumerate() {
        match e.0 {
            "BLOCK" => {
                blocks.insert(e.s(2), i);
            }
            "LAYER" => {
                layers.insert(
                    e.s(2),
                    if e.n(70, 0.) as i32 & 1 != 0 {
                        -1
                    } else {
                        e.n(62, 7.) as i32
                    },
                );
            }
            _ => (),
        }
    }
    let mut stack = vec![(
        es.iter()
            .position(|e| e.0 == "SECTION" && e.s(2) == "ENTITIES")
            .ok_or("Нет ENTITIES")?
            + 1,
        Mat(1., 0., 0., 1., (0., 0.)),
        0,
    )];
    let mut shapes = vec![];
    let mut budget = 1000000;
    while let Some((mut i, m, depth)) = stack.pop() {
        while let Some(e) = es.get(i) {
            i += 1;
            budget -= 1;
            if budget == 0 || depth > 32 {
                return Err("Слишком сложные блоки".into());
            }
            if matches!(e.0, "ENDBLK" | "ENDSEC") {
                break;
            }
            let lc = *layers.get(e.s(8)).unwrap_or(&7);
            if lc < 0 || e.n(60, 0.) != 0. || e.n(67, 0.) != 0. {
                continue;
            }
            let mut color = e.n(62, 256.) as i32;
            if color == 256 {
                color = lc
            }
            let mut pts = vec![];
            let mut curve = false;
            let mut text = None;
            match e.0 {
                "INSERT" => {
                    let j = *blocks.get(e.s(2)).ok_or("Блок не найден")?;
                    let (s, c) = e.n(50, 0.).to_radians().sin_cos();
                    let x = e.n(41, 1.);
                    let y = e.n(42, 1.);
                    let a = m.v((x * c, x * s));
                    let b = m.v((-y * s, y * c));
                    let mut t = Mat(a.0, a.1, b.0, b.1, m.p(e.p(10)));
                    let o = t.v(es[j].p(10));
                    t.4 .0 -= o.0;
                    t.4 .1 -= o.1;
                    stack.push((i, m, depth));
                    stack.push((j + 1, t, depth + 1));
                    break;
                }
                "SPLINE" | "LWPOLYLINE" => {
                    pts = e.vals(10).into_iter().zip(e.vals(20)).collect();
                    if e.0 == "SPLINE" {
                        curve = true;
                        if pts.first() == pts.last() {
                            pts.reverse()
                        }
                        let knots = e.vals(40);
                        if e.n(71, 0.) != 3.
                            || pts.len() < 4
                            || pts.len() % 3 != 1
                            || knots.len() != pts.len() + 4
                            || knots[4..knots.len() - 4]
                                .chunks(3)
                                .any(|x| x[0] != x[1] || x[1] != x[2])
                            || e.vals(41).iter().any(|w| *w != 1.)
                        {
                            return Err("Неподдерживаемый сплайн".into());
                        }
                    } else {
                        if e.vals(42).iter().any(|v| *v != 0.) {
                            return Err("Дуговая полилиния".into());
                        }
                        if !pts.is_empty() && e.n(70, 0.) as i32 & 1 != 0 {
                            pts.push(pts[0])
                        }
                    }
                }
                "POLYLINE" => {
                    while let Some(v) = es.get(i) {
                        if v.0 != "VERTEX" {
                            break;
                        }
                        if v.n(42, 0.) != 0. {
                            return Err("Дуговая полилиния".into());
                        }
                        pts.push(v.p(10));
                        i += 1
                    }
                    if !pts.is_empty() && e.n(70, 0.) as i32 & 1 != 0 {
                        pts.push(pts[0])
                    }
                }
                "LINE" => pts = vec![e.p(10), e.p(11)],
                "SOLID" => pts = vec![e.p(10), e.p(11), e.p(13), e.p(12)],
                "CIRCLE" | "ELLIPSE" | "ARC" => {
                    curve = true;
                    let (x, y) = e.p(10);
                    let ell = e.0 == "ELLIPSE";
                    let (a, b) = if ell { e.p(11) } else { (e.n(40, 0.), 0.) };
                    let r = if ell { e.n(40, 1.) } else { 1. } * e.n(230, 1.);
                    let (mut t, mut end) = if ell {
                        (e.n(41, 0.), e.n(42, std::f64::consts::TAU))
                    } else {
                        (e.n(50, 0.).to_radians(), e.n(51, 360.).to_radians())
                    };
                    if end <= t {
                        end += std::f64::consts::TAU
                    }
                    if !(0.0..=6.284).contains(&(end - t)) {
                        return Err("Угол дуги".into());
                    }
                    let n = ((end - t) / 1.570797).ceil() as usize;
                    let step = (end - t) / n as f64;
                    let h = 4. / 3. * (step / 4.).tan();
                    let p = |u: f64, k: f64| {
                        let (s, c) = u.sin_cos();
                        (
                            x + a * (c - k * s) - r * b * (s + k * c),
                            y + b * (c - k * s) + r * a * (s + k * c),
                        )
                    };
                    pts.push(p(t, 0.));
                    for _ in 0..n {
                        pts.push(p(t, h));
                        t += step;
                        pts.push(p(t, -h));
                        pts.push(p(t, 0.))
                    }
                }
                "MTEXT" | "TEXT" => {
                    let v = e.s(1).rsplit(';').next().unwrap();
                    if !v.chars().all(|c| c as u32 <= 255) {
                        return Err("Шрифт текста не поддерживается".into());
                    }
                    pts.push(e.p(10));
                    text = Some((v.into(), e.n(40, 1.) * m.0.hypot(m.1)))
                }
                "SEQEND" | "VERTEX" => continue,
                other => return Err(format!("Не поддерживается: {other}")),
            }
            for p in &mut pts {
                *p = m.p(*p);
                if !p.0.is_finite() || !p.1.is_finite() {
                    return Err("Координаты".into());
                }
            }
            if !pts.is_empty() {
                shapes.push(Shape {
                    pts,
                    curve,
                    color,
                    fill: e.0 == "SOLID",
                    text,
                })
            }
        }
    }
    Ok(shapes)
}
fn pdf(shapes: Vec<Shape>) -> R<Vec<u8>> {
    let (mut x, mut y, mut a, mut b) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for s in &shapes {
        let mut bound = |u: f64, v: f64| {
            x = x.min(u);
            a = a.max(u);
            y = y.min(v);
            b = b.max(v)
        };
        if !s.curve {
            for &(u, v) in &s.pts {
                bound(u, v)
            }
            continue;
        }
        let mut p = s.pts[0];
        bound(p.0, p.1);
        for c in s.pts[1..].chunks_exact(3) {
            let (q, r, t) = (c[0], c[1], c[2]);
            bound(t.0, t.1);
            for (u, v, w, z) in [(p.0, q.0, r.0, t.0), (p.1, q.1, r.1, t.1)] {
                let aa = z - 3. * w + 3. * v - u;
                let bb = w - 2. * v + u;
                let cc = v - u;
                let disc = (bb * bb - aa * cc).sqrt();
                for h in if aa.abs() < 1e-12 {
                    [-cc / (2. * bb), -1.]
                } else {
                    [(-bb + disc) / aa, (-bb - disc) / aa]
                } {
                    if h > 0. && h < 1. {
                        let g = 1. - h;
                        let eval = |l: f64, m: f64, n: f64, o: f64| {
                            g * g * g * l + 3. * g * g * h * m + 3. * g * h * h * n + h * h * h * o
                        };
                        bound(eval(p.0, q.0, r.0, t.0), eval(p.1, q.1, r.1, t.1))
                    }
                }
            }
            p = t;
        }
    }
    let (dx, dy) = (a - x, b - y);
    if !dx.is_finite() || !dy.is_finite() || dx.max(dy) <= 0. {
        return Err("Пустой чертёж".into());
    }
    let ratio = dx.max(1e-8) / dy.max(1e-8);
    let ht = 345.6_f64.max(288. / ratio).min(1152.).min(1152. / ratio);
    let (w, h) = ((ht * ratio).max(288.), ht.max(144.));
    let k = (w / dx).min(h / dy) / 1.1;
    let mut data = String::from("0.72 w 0 j 0 J\n");
    for s in shapes {
        let col = match s.color {
            137 => "0.1490196078 0.2980392157 0.2980392157",
            150 => "0 0.4980392157 1",
            152 => "0 0.32157 0.64706",
            1 => "1 0 0",
            2 => "1 1 0",
            3 => "0 1 0",
            4 => "0 1 1",
            5 => "0 0 1",
            6 => "1 0 1",
            _ => "0 0 0",
        };
        writeln!(data, "{col} RG {col} rg").unwrap();
        for (i, (u, v)) in s.pts.iter().enumerate() {
            let px = (u - x - dx / 2.) * k + w / 2.;
            let py = (v - y - dy / 2.) * k + h / 2.;
            if let Some((t, size)) = &s.text {
                let hex: String = t.chars().map(|c| format!("{:02X}", c as u8)).collect();
                writeln!(
                    data,
                    "BT /F {:.5} Tf {px:.6} {py:.6} Td <{hex}> Tj ET",
                    size * k / 0.718
                )
                .unwrap();
                break;
            }
            let line = if s.curve && i > 0 {
                let j = (i - 1) / 3 * 3;
                s.pts[j] == s.pts[j + 1] && s.pts[j + 2] == s.pts[j + 3]
            } else {
                false
            };
            if line && i % 3 != 0 {
                continue;
            }
            let op = if i == 0 {
                "m"
            } else if line || !s.curve {
                "l"
            } else if i % 3 == 0 {
                "c"
            } else {
                ""
            };
            writeln!(data, "{px:.6} {py:.6} {op}").unwrap();
        }
        if s.text.is_none() {
            data.push_str(if s.fill { "f\n" } else { "S\n" })
        }
    }
    let compressed = flate2::read::ZlibEncoder::new(data.as_bytes(), flate2::Compression::fast());
    let mut bytes = vec![];
    std::io::copy(&mut { compressed }, &mut bytes).map_err(|e| e.to_string())?;
    let mut out = b"%PDF-1.4\n%\xff\xff\xff\xff\n".to_vec();
    let mut offsets = vec![];
    for(i,obj)in ["<< /Type /Catalog /Pages 2 0 R >>".into(),"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.9} {h:.9}] /Resources << /Font << /F 4 0 R >> >> /Contents 5 0 R >>"),"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),format!("<< /Length {} /Filter /FlateDecode >>\nstream",bytes.len())].iter().enumerate(){offsets.push(out.len());out.extend(format!("{} 0 obj\n{obj}\n",i+1).bytes());if i==4{out.extend(&bytes);out.extend(b"\nendstream\n")}out.extend(b"endobj\n")}
    let pos = out.len();
    out.extend(b"xref\n0 6\n0000000000 65535 f \n");
    for o in offsets {
        out.extend(format!("{o:010} 00000 n \n").bytes())
    }
    out.extend(format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{pos}\n%%EOF\n").bytes());
    Ok(out)
}
pub fn convert(p: &Path) -> R<()> {
    use std::{fs, io::Write};
    let raw = fs::read(p).map_err(|e| e.to_string())?;
    let src = std::str::from_utf8(&raw)
        .map(std::borrow::Cow::Borrowed)
        .unwrap_or_else(|_| {
            std::borrow::Cow::Owned(raw.iter().map(|b| *b as char).collect::<String>())
        });
    let data = pdf(parse(&src)?)?;
    let dest = p.with_extension("pdf");
    let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
    let mut f = fs::File::create_new(&tmp).map_err(|e| e.to_string())?;
    let write = f.write_all(&data);
    drop(f);
    write.and_then(|_| fs::rename(&tmp, dest)).map_err(|e| {
        let _ = fs::remove_file(tmp);
        e.to_string()
    })
}
