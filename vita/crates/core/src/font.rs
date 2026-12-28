//! An 8×8 font for the overlay: ASCII 32..=95 drawn for this project, a byte per row, bit 0 on the left.
//! Lower case is shown as capitals.
const ROWS: [&str; 64] = [
    "", "2 2 2 2 . 2", "5 5", "5 v 5 v 5", "4 u 1 e g f 4", "h 8 4 2 h", "6 9 6 l 9 m", "2 2", "4 2 2 2 4", "2 4 4 4 2",
    ". l e l", ". 4 v 4", ". . . . 4 2", ". . e", ". . . . . 4", "g 8 4 2 1", "e h p l j h e", "4 6 4 4 4 4 e",
    "e h g c 2 1 v", "e h g c g h e", "8 c a 9 v 8 8", "v 1 f g g h e", "e 1 1 f h h e", "v g 8 8 4 4 4", "e h h e h h e",
    "e h h u g g e", ". 4 . . 4", ". 4 . . 4 2", "8 4 2 4 8", ". e . e", "2 4 8 4 2", "e h g c 4 . 4", "e h t l t 1 e",
    "e h h v h h h", "f h h f h h f", "e h 1 1 1 h e", "f h h h h h f", "v 1 1 f 1 1 v", "v 1 1 f 1 1 1", "e h 1 t h h e",
    "h h h v h h h", "e 4 4 4 4 4 e", "g g g g g h e", "h 9 5 3 5 9 h", "1 1 1 1 1 1 v", "h r l l h h h", "h j l l p h h",
    "e h h h h h e", "f h h f 1 1 1", "e h h h l 9 m", "f h h f 5 9 h", "e h 1 e g h e", "v 4 4 4 4 4 4", "h h h h h h e",
    "h h h h h a 4", "h h h l l r h", "h h a 4 a h h", "h h a 4 4 4 4", "v g 8 4 2 1 v", "e 2 2 2 2 2 e", "1 2 4 8 g",
    "e 8 8 8 8 8 e", "4 a h", ". . . . . . v",
];

/// The side of the sheet in use.
pub fn side() -> usize {
    if crate::pack::pack().is_some() { 128 } else { 64 }
}
/// The letter that stands for one with an accent, which the sheet does not have.
fn bare(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        'Á' | 'À' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'A',
        'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
        'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'O',
        'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
        'Ç' => 'C',
        'Ñ' => 'N',
        'ª' => 'a',
        'º' | '°' => 'o',
        '“' | '”' => '"',
        '‘' | '’' => '\'',
        '–' | '—' => '-',
        c => c,
    }
}
/// Where a character is on the sheet, in pixels, and how far it moves the pen.
pub fn letter(c: char) -> ([f32; 2], f32) {
    let c = bare(c);
    let cell = |i: usize, row: usize| [(i % row * 8) as f32, (i / row * 8) as f32];
    match crate::pack::pack() {
        Some(p) => {
            let i = if (c as usize) < 127 { c as usize } else { 63 };
            (cell(i, 16), p.widths[i] as f32)
        }
        None => (cell((c.to_ascii_uppercase() as usize).wrapping_sub(32).min(63), 8), 6.0),
    }
}
/// A place on the sheet that is all solid.
pub fn solid() -> [f32; 2] {
    // The middle of `[`'s stem, or the first cell, which no character uses.
    const STEM: usize = b'[' as usize - 32;
    if crate::pack::pack().is_some() { [4.0, 4.0] } else { [(STEM % 8 * 8) as f32 + 1.5, (STEM / 8 * 8) as f32 + 3.5] }
}
/// The sheet to draw from.
pub fn sheet() -> Vec<u8> {
    let Some(p) = crate::pack::pack() else { return own_sheet() };
    let mut px = p.font.clone();
    (0..8).for_each(|y| px[y * 128 * 4..][..32].fill(255));
    px
}

/// The eight rows of a character.
pub fn glyph(c: char) -> [u8; 8] {
    let c = c.to_ascii_uppercase() as u32;
    let mut out = [0; 8];
    if let Some(rows) = c.checked_sub(32).and_then(|i| ROWS.get(i as usize)) {
        for (o, row) in out.iter_mut().zip(rows.split(' ')) {
            *o = u8::from_str_radix(row, 32).unwrap_or(0);
        }
    }
    out
}

/// A 64×64 RGBA sheet, eight characters a row; the last cell (`_`'s neighbour, 63 is `_`) is followed by none.
fn own_sheet() -> Vec<u8> {
    let mut px = vec![0; 64 * 64 * 4];
    for i in 0..64u32 {
        for (y, row) in glyph(char::from_u32(32 + i).unwrap()).into_iter().enumerate() {
            for x in (0..8).filter(|x| row >> x & 1 != 0) {
                let at = ((i as usize / 8 * 8 + y) * 64 + i as usize % 8 * 8 + x) * 4;
                px[at..at + 4].fill(255);
            }
        }
    }
    px
}
