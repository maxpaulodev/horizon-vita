//! The names of a class's fields, for the little that is in no file: the order of the game's lists.
use horizon_assets::zip::Zip;

struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn u16(&mut self) -> Option<usize> {
        Some(u16::from_be_bytes(self.take(2)?.try_into().unwrap()) as usize)
    }
    fn u32(&mut self) -> Option<usize> {
        Some(u32::from_be_bytes(self.take(4)?.try_into().unwrap()) as usize)
    }
}
fn parse(bytes: &[u8]) -> Option<Vec<String>> {
    let mut b = Bytes(bytes);
    (b.u32()? == 0xcafe_babe).then_some(())?;
    b.u32()?;
    let count = b.u16()?;
    // The texts among its constants; longs and doubles take two places.
    let mut texts = vec![None];
    while texts.len() < count {
        let tag = b.take(1)?[0];
        let n = match tag {
            1 => b.u16()?,
            3 | 4 | 9..=12 | 17 | 18 => 4,
            5 | 6 => 8,
            7 | 8 | 16 | 19 | 20 => 2,
            15 => 3,
            _ => return None,
        };
        let body = b.take(n)?;
        texts.push((tag == 1).then(|| String::from_utf8_lossy(body).into_owned()));
        if n == 8 {
            texts.push(None);
        }
    }
    b.take(6)?;
    let interfaces = b.u16()?;
    b.take(interfaces * 2)?;
    (0..b.u16()?)
        .map(|_| {
            b.u16()?;
            let name = texts.get(b.u16()?)?.clone()?;
            b.u16()?;
            for _ in 0..b.u16()? {
                b.u16()?;
                let n = b.u32()?;
                b.take(n)?;
            }
            Some(name)
        })
        .collect()
}

/// The names of a class's fields, in the order they were written.
pub fn fields(jar: &Zip, class: &str) -> Vec<String> {
    jar.read(&format!("{class}.class")).ok().and_then(|b| parse(&b)).unwrap_or_default()
}
