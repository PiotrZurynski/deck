//! Wbudowane GIF-y w stylu pixel-art, generowane w programie (bez plików z zewnątrz i cudzych grafik).
//! Przezroczyste tło, ciemny obrys dorysowywany automatycznie, płynne zapętlone animacje.
//! Scenki do motywów (Święta, Aptivo, Brutal, Mono, Pastel). Zwierzaki z motywu Zoo żyją tylko w ui.html (na słupkach).

/// (klucz, nazwa w oknie)
pub const NAMES: [(&str, &str); 6] = [
    ("tree", "Choinka"),
    ("snowman", "Bałwan"),
    ("mug", "Kawa"),
    ("boombox", "Radio"),
    ("ghost", "Duszek"),
    ("bunny", "Króliczek"),
];

const OUTLINE: u32 = 0x3b2a20;

/// Paleta znaków używanych w siatkach (cyfry 1–5 to lampki choinki, kolor zależy od klatki).
fn pal(c: char) -> Option<u32> {
    Some(match c {
        'o' => 0xf08a3c, // pomarańcz (nos bałwana)
        'w' => 0xfff8e8, // kremowa biel (króliczek)
        't' => 0x2f9e55, // choinka
        'T' => 0x1f7a3f,
        'y' => 0xffd43b, // gwiazda
        'Y' => 0xfff3a8,
        'n' => 0x8a5a3b, // pień
        'R' => 0xd7263d, // czerwień (doniczka, szalik, guziki)
        'W' => 0xffffff, // śnieg / duszek
        's' => 0xdfe8f5, // cień śniegu
        'k' => 0x2b2b2b, // czarny (kapelusz, oczy)
        'C' => 0xf26b50, // koral (kubek)
        'D' => 0xc9452f,
        'c' => 0x6b3b1f, // kawa
        'm' => 0xd9d2c5, // spodek
        'v' => 0xece7de, // para
        'x' => 0xff6b9a, // róż (głośniki, nutki, serca)
        'u' => 0x6c7bff, // wyświetlacz
        'P' => 0xffb3c8, // róż jasny (uszy, policzki)
        _ => return None,
    })
}

// ---------- siatki ----------

fn rows(name: &str) -> &'static [&'static str] {
    match name {
        "tree" => &[
            ".......y.......",
            "......yYy......",
            ".......y.......",
            ".......t.......",
            "......ttt......",
            ".....t1ttt.....",
            "....tttTtt2....",
            ".....tt3tt.....",
            "....ttttt4t....",
            "...tTttttttt...",
            "....t5ttttt....",
            "...ttttttt1tt..",
            "..ttt2tTttttt..",
            ".tttttttt3tttt.",
            "......nnn......",
            "......nnn......",
            "....RRRRRRR....",
            ".....RRRRR.....",
        ],
        "snowman" => &[
            "....kkkkk....",
            "....kRRRk....",
            "..kkkkkkkkk..",
            "...WWWWWWW...",
            "..WWkWWWkWW..",
            "..WWWWoWWWW..",
            "..WWWWWWWWs..",
            "...WWWWWWs...",
            "..RRRRRRRRR..",
            ".WWWWWRRWWWW.",
            "WWWWWWkWWWWWs",
            "WWWWWWWWWWWWs",
            "WWWWWWkWWWWWs",
            "WWWWWWWWWWWss",
            ".WWWWWWWWWss.",
            "..sWWWWWWss..",
        ],
        "mug" => &[
            ".DDDDDDDDD...",
            ".DcccccccD...",
            ".CCCCCCCCCDD.",
            ".CCCWCWCCC.D.",
            ".CCWWWWWCC.D.",
            ".CCCWWWCCCDD.",
            ".CCCCWCCCC...",
            "..CCCCCCC....",
            "mmmmmmmmmmm..",
        ],
        "boombox" => &[
            "...kkkkkkkkkk...",
            "...k........k...",
            "yyyyyyyyyyyyyyyy",
            "ykkkyyuuuuyykkky",
            "ykxkyyuuuuyykxky",
            "ykkkyyyyyyyykkky",
            "yyyyyyRyRyRyyyyy",
            "yyyyyyyyyyyyyyyy",
        ],
        "ghost" => &[
            "....WWWWW....",
            "...WWWWWWW...",
            "..WWWWWWWWW..",
            ".WWWWWWWWWWW.",
            ".WWWkWWWkWWW.",
            ".WWWkWWWkWWW.",
            ".WWWWWWWWWWW.",
            ".WWWWWkkWWWW.",
            ".WWWWWWWWWWW.",
            ".WWWWWWWWWWW.",
            ".WWWWWWWWWWW.",
            ".W.WWW.WWW.W.",
        ],
        "bunny" => &[
            "..ww...ww..",
            "..wPw.wPw..",
            "..wPw.wPw..",
            "..www.www..",
            ".wwwwwwwww.",
            "wwwwwwwwwww",
            "wwkwwwwwkww",
            "wwwwwxwwwww",
            "wPwwwwwwwPw",
            ".wwwwwwwww.",
            ".wwwwwwwww.",
            "..ww...ww..",
        ],
        _ => &[],
    }
}

// małe elementy animacji
const NOTE: [&str; 5] = [".xx", ".x.", ".x.", "xx.", "xx."];
const HEART: [&str; 4] = [".x.x.", "xxxxx", ".xxx.", "..x.."];

// ---------- płótno ----------

struct Canvas {
    w: usize,
    h: usize,
    px: Vec<Option<u32>>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Canvas {
        Canvas { w, h, px: vec![None; w * h] }
    }

    fn set(&mut self, x: i32, y: i32, c: u32) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.px[y as usize * self.w + x as usize] = Some(c);
        }
    }

    /// Nakłada siatkę (lewy górny róg postaci w x, y) z obrysem `outline` wokół jej pikseli.
    /// `color` zamienia znak na kolor (pozwala podmieniać np. oczy przy mrugnięciu albo kolory lampek).
    fn stamp(&mut self, grid: &[&str], x: i32, y: i32, outline: Option<u32>, color: &dyn Fn(usize, usize, char) -> Option<u32>) {
        let g: Vec<Vec<char>> = grid.iter().map(|r| r.chars().collect()).collect();
        let at = |cx: i32, cy: i32| -> Option<u32> {
            if cx < 0 || cy < 0 {
                return None;
            }
            let row = g.get(cy as usize)?;
            let ch = *row.get(cx as usize)?;
            if ch == '.' { None } else { color(cx as usize, cy as usize, ch) }
        };
        let (gw, gh) = (g.iter().map(|r| r.len()).max().unwrap_or(0) as i32, g.len() as i32);
        if let Some(oc) = outline {
            for cy in -1..=gh {
                for cx in -1..=gw {
                    if at(cx, cy).is_none() && (at(cx + 1, cy).is_some() || at(cx - 1, cy).is_some() || at(cx, cy + 1).is_some() || at(cx, cy - 1).is_some()) {
                        self.set(x + cx, y + cy, oc);
                    }
                }
            }
        }
        for cy in 0..gh {
            for cx in 0..gw {
                if let Some(c) = at(cx, cy) {
                    self.set(x + cx, y + cy, c);
                }
            }
        }
    }

    /// RGBA powiększone `scale` razy (przezroczyste tło).
    fn rgba(&self, scale: usize) -> (usize, usize, Vec<u8>) {
        let (w, h) = (self.w * scale, self.h * scale);
        let mut out = vec![0u8; w * h * 4];
        for y in 0..self.h {
            for x in 0..self.w {
                if let Some(c) = self.px[y * self.w + x] {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let i = ((y * scale + dy) * w + x * scale + dx) * 4;
                            out[i] = (c >> 16) as u8;
                            out[i + 1] = (c >> 8) as u8;
                            out[i + 2] = c as u8;
                            out[i + 3] = 255;
                        }
                    }
                }
            }
        }
        (w, h, out)
    }
}

/// Prosty generator liczb pseudolosowych (powtarzalne położenia śniegu itp.).
fn rnd(seed: u32) -> u32 {
    let mut x = seed.wrapping_mul(747796405).wrapping_add(2891336453);
    x = ((x >> ((x >> 28) + 4)) ^ x).wrapping_mul(277803737);
    (x >> 22) ^ x
}

// ---------- animacje: lista klatek (płótno + czas w setnych sekundy) ----------

fn frames(name: &str) -> Vec<(Canvas, u16)> {
    let tri = |i: usize, n: usize| -> f32 { (i as f32 / n as f32 * std::f32::consts::TAU).sin() };
    match name {
        "tree" => {
            // lampki zmieniają kolory po kolei, gwiazda migocze
            let g = rows("tree");
            let lights = [0xff3b3b, 0xffd23f, 0x3fa7ff, 0xff7bd5, 0xffffff];
            (0..10)
                .map(|f| {
                    let mut c = Canvas::new(17, 20);
                    let col = move |_: usize, _: usize, ch: char| -> Option<u32> {
                        match ch {
                            '1'..='5' => {
                                let k = ch as usize - '1' as usize;
                                if (k + f) % 3 == 0 { Some(0x1f7a3f) } else { Some(lights[(k + f) % 5]) }
                            }
                            'y' if f % 2 == 1 => pal('Y'),
                            'Y' if f % 2 == 1 => pal('W'),
                            _ => pal(ch),
                        }
                    };
                    c.stamp(g, 1, 1, Some(OUTLINE), &col);
                    (c, 22)
                })
                .collect()
        }
        "snowman" => {
            // śnieg pada wokół, bałwan mruga raz na pętlę
            let g = rows("snowman");
            let n = 12;
            (0..n)
                .map(|f| {
                    let (w, h) = (21usize, 20usize);
                    let mut c = Canvas::new(w, h);
                    for k in 0..16u32 {
                        let x0 = (rnd(k * 7 + 1) % w as u32) as i32;
                        let sp = 1 + (rnd(k * 13 + 5) % 2) as i32;
                        let y = ((rnd(k * 31 + 9) % h as u32) as i32 + f as i32 * sp) % h as i32;
                        let x = x0 + if (f + k as usize) % 4 < 2 { 0 } else { 1 };
                        c.set(x, y, 0xffffff);
                    }
                    let blink = f == 7;
                    let col = move |_: usize, _: usize, ch: char| if blink && ch == 'k' { pal('W') } else { pal(ch) };
                    // kapelusz zostaje czarny przy mrugnięciu: mrugają tylko oczy (wiersz 4)
                    let col2 = move |x: usize, y: usize, ch: char| if y == 4 { col(x, y, ch) } else { pal(ch) };
                    c.stamp(g, 4, 3, Some(OUTLINE), &col2);
                    (c, 12)
                })
                .collect()
        }
        "mug" => {
            // trzy smużki pary unoszą się i falują
            let g = rows("mug");
            let n = 10;
            (0..n)
                .map(|f| {
                    let mut c = Canvas::new(15, 17);
                    for (s, sx) in [(0usize, 4i32), (1, 7), (2, 10)] {
                        for k in 0..4 {
                            let y = 6 - ((k * 2 + f + s * 3) % 7) as i32;
                            let x = sx + (tri(f + k + s * 2, n) * 1.2).round() as i32;
                            if y >= 0 {
                                c.set(x, y, pal('v').unwrap());
                            }
                        }
                    }
                    c.stamp(g, 1, 7, Some(OUTLINE), &|_, _, ch| pal(ch));
                    (c, 12)
                })
                .collect()
        }
        "boombox" => {
            // głośniki pulsują w rytm, nutki wylatują i unoszą się
            let g = rows("boombox");
            let n = 8;
            (0..n)
                .map(|f| {
                    let mut c = Canvas::new(20, 18);
                    let beat = f % 2 == 0;
                    let col = move |_: usize, _: usize, ch: char| match ch {
                        'x' if beat => pal('x'),
                        'x' => Some(0xc2457a),
                        'k' if beat => pal('k'),
                        _ => pal(ch),
                    };
                    let dy = if beat { 0 } else { 1 };
                    c.stamp(g, 2, 9 + dy, Some(OUTLINE), &col);
                    for (k, nx) in [(0usize, 1i32), (1, 15)] {
                        let t = (f + k * 4) % n;
                        let y = 8 - t as i32;
                        let x = nx + if t % 4 < 2 { 0 } else { 1 };
                        if y >= 0 {
                            c.stamp(&NOTE, x, y, None, &|_, _, ch| pal(ch));
                        }
                    }
                    (c, 14)
                })
                .collect()
        }
        "ghost" => {
            // unosi się w górę i w dół, faluje dołem, mruga
            let g = rows("ghost");
            let alt: Vec<&str> = g.iter().take(11).copied().chain(["..WWW.WWW.W.."]).collect();
            let n = 12;
            (0..n)
                .map(|f| {
                    let mut c = Canvas::new(15, 17);
                    let dy = (tri(f, n) * 1.6).round() as i32;
                    let blink = f == 5;
                    let col = move |_: usize, y: usize, ch: char| if blink && ch == 'k' && (y == 4 || y == 5) { pal('W') } else { pal(ch) };
                    let grid: &[&str] = if f % 2 == 0 { g } else { &alt };
                    c.stamp(grid, 1, 3 + dy, Some(0x111111), &col);
                    (c, 10)
                })
                .collect()
        }
        "bunny" => {
            // podskakuje, a nad nim unoszą się serduszka
            let g = rows("bunny");
            let hops = [0, 1, 3, 4, 3, 1, 0, 0, 0, 0];
            (0..hops.len())
                .map(|f| {
                    let mut c = Canvas::new(17, 21);
                    let blink = f == 8;
                    let col = move |_: usize, y: usize, ch: char| if blink && ch == 'k' && y == 6 { pal('w') } else { pal(ch) };
                    c.stamp(g, 3, 8 - hops[f], Some(0x8b6f86), &col);
                    let t = f as i32;
                    c.stamp(&HEART, 11, 5 - t / 2, None, &|_, _, ch| pal(ch));
                    if f >= 4 {
                        c.stamp(&HEART, 1, 9 - (t - 4), None, &|_, _, ch| pal(ch).map(|_| 0xff9fc0));
                    }
                    (c, 9)
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

/// Animowany GIF (przezroczyste tło, zapętlony).
pub fn gif(name: &str) -> Option<Vec<u8>> {
    use gif::{DisposalMethod, Encoder, Frame, Repeat};
    let fr = frames(name);
    let first = &fr.first()?.0;
    let scale = if first.w > 18 { 7 } else { 8 };
    let (w, h) = (first.w * scale, first.h * scale);
    let mut out = Vec::new();
    {
        let mut enc = Encoder::new(&mut out, w as u16, h as u16, &[]).ok()?;
        enc.set_repeat(Repeat::Infinite).ok()?;
        for (c, delay) in fr {
            let (_, _, mut rgba) = c.rgba(scale);
            let mut f = Frame::from_rgba_speed(w as u16, h as u16, &mut rgba, 10);
            f.delay = delay;
            f.dispose = DisposalMethod::Background;
            enc.write_frame(&f).ok()?;
        }
    }
    Some(out)
}

/// Miniatura do okna (pierwsza klatka, RGBA).
pub fn thumb(name: &str) -> (usize, usize, Vec<u8>) {
    frames(name).into_iter().next().map(|(c, _)| c.rgba(4)).unwrap_or((1, 1, vec![0; 4]))
}

/// Pierwsza klatka dowolnego GIF-a w RGBA (miniatury własnych GIF-ów z folderu `gifs`).
pub fn first_frame(bytes: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    // uszkodzony plik nie może wywrócić okna
    // (status::catch: hak paniki nie zamyka programu, choć miniatury liczy wątek okna)
    crate::status::catch(|| first_frame_inner(bytes))
}

fn first_frame_inner(bytes: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut opts = gif::DecodeOptions::new();
    opts.set_memory_limit(gif::MemoryLimit::Bytes(std::num::NonZeroU64::new(32 * 1024 * 1024)?));
    opts.set_color_output(gif::ColorOutput::RGBA);
    let mut dec = opts.read_info(bytes).ok()?;
    let (w, h) = (dec.width() as usize, dec.height() as usize);
    if w == 0 || h == 0 || w * h > 2048 * 2048 {
        return None;
    }
    let fr = dec.read_next_frame().ok()??;
    let mut canvas = vec![0u8; w * h * 4];
    let (l, t, fw, fh) = (fr.left as usize, fr.top as usize, fr.width as usize, fr.height as usize);
    for y in 0..fh.min(h.saturating_sub(t)) {
        for x in 0..fw.min(w.saturating_sub(l)) {
            let si = (y * fw + x) * 4;
            let di = ((t + y) * w + l + x) * 4;
            if si + 4 <= fr.buffer.len() {
                canvas[di..di + 4].copy_from_slice(&fr.buffer[si..si + 4]);
            }
        }
    }
    Some((w, h, canvas))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grids_are_rectangular_and_render() {
        for (k, _) in NAMES {
            let g = rows(k);
            assert!(!g.is_empty(), "{k}");
            assert!(g.iter().all(|r| r.chars().count() == g[0].chars().count()), "nierówne wiersze: {k}");
            assert!(gif(k).is_some(), "gif: {k}");
        }
    }

    /// Zapisuje wszystkie GIF-y do katalogu z SPRITES_OUT (podgląd przy tworzeniu grafik).
    #[test]
    fn dump() {
        if let Ok(dir) = std::env::var("SPRITES_OUT") {
            for (k, _) in NAMES {
                std::fs::write(format!("{dir}/{k}.gif"), gif(k).unwrap()).unwrap();
            }
        }
    }
}
