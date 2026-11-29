//! Hardware points: one point format shared by the field device's Modbus client (32-bit float points, docs/hil.md) and, later,
//! the model's hardware devices (`device`: one I/O thread per device). A point is some registers (or one bit) of a device, read as a number; `decode` and `encode`
//! turn the raw 16-bit words of one point into that number and back.

pub mod device;
pub use device::{probe, Device, Reading};

/// The four Modbus tables, by what reads them (the read function is `table as u8 + 1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Table {
    Coil,
    Discrete,
    Holding,
    Input,
}

/// How a point's words are read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ty {
    Bit,
    U16,
    I16,
    U32,
    I32,
    F32,
}

impl Ty {
    /// How many 16-bit registers one value takes.
    pub fn words(self) -> usize {
        match self {
            Ty::U32 | Ty::I32 | Ty::F32 => 2,
            _ => 1,
        }
    }
}

/// Which word of a 32-bit value comes first. `Big` is the high word first, which is LabJack's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WordOrder {
    Big,
    Little,
}

/// From the model's side: `In` is device to model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    In,
    Out,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub name: String,
    pub table: Table,
    pub address: u16,
    pub ty: Ty,
    pub order: WordOrder,
    pub dir: Dir,
    pub initial: f64,
    pub safe: f64,
}

/// A hardware device of a model (`hardware:`): one Modbus TCP endpoint and the points the model exchanges with it.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceSpec {
    pub name: String,
    /// `host:port`, with or without a `tcp://` in front.
    pub endpoint: String,
    pub unit_id: u8,
    /// How often the I/O thread polls the `In` points.
    pub period_ms: u64,
    /// How long a connect or a request may take before the device counts as down.
    pub timeout_ms: u64,
    /// Rewrite every output at least every 250 ms, so the device's own watchdog sees a live writer.
    pub watchdog: bool,
    pub points: Vec<Point>,
}

/// The two words of a 32-bit value in wire order (`order` is its own inverse).
fn ordered(p: &Point, w: [u16; 2]) -> [u16; 2] {
    match p.order {
        WordOrder::Big => w,
        WordOrder::Little => [w[1], w[0]],
    }
}

/// The value of point `p` in `regs`, its words as read. NaN when `regs` is too short.
pub fn decode(p: &Point, regs: &[u16]) -> f64 {
    let raw = match regs.get(..p.ty.words()) {
        Some(&[a]) => u32::from(a),
        Some(&[a, b]) => {
            let [hi, lo] = ordered(p, [a, b]);
            u32::from(hi) << 16 | u32::from(lo)
        }
        _ => return f64::NAN,
    };
    match p.ty {
        Ty::Bit => f64::from(u8::from(raw != 0)),
        Ty::U16 | Ty::U32 => f64::from(raw),
        Ty::I16 => f64::from(raw as u16 as i16),
        Ty::I32 => f64::from(raw as i32),
        Ty::F32 => f64::from(f32::from_bits(raw)),
    }
}

/// The words that put `x` into point `p`. `None` for NaN or infinity, and for a value the type cannot hold (an integer type
/// takes the nearest whole number; a float32 takes anything it can hold finite).
pub fn encode(p: &Point, x: f64) -> Option<Vec<u16>> {
    if !x.is_finite() {
        return None;
    }
    let whole = x.round();
    let split = |u: u32| ordered(p, [(u >> 16) as u16, u as u16]).to_vec();
    match p.ty {
        Ty::Bit => Some(vec![u16::from(x != 0.0)]),
        Ty::U16 => (0.0..=65535.0).contains(&whole).then(|| vec![whole as u16]),
        Ty::I16 => (-32768.0..=32767.0)
            .contains(&whole)
            .then(|| vec![whole as i16 as u16]),
        Ty::U32 => (0.0..=4294967295.0)
            .contains(&whole)
            .then(|| split(whole as u32)),
        Ty::I32 => (-2147483648.0..=2147483647.0)
            .contains(&whole)
            .then(|| split(whole as i32 as u32)),
        Ty::F32 => Some(x as f32)
            .filter(|f| f.is_finite())
            .map(|f| split(f.to_bits())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(ty: Ty, order: WordOrder) -> Point {
        Point {
            name: "p".into(),
            table: Table::Holding,
            address: 0,
            ty,
            order,
            dir: Dir::In,
            initial: 0.0,
            safe: 0.0,
        }
    }

    #[test]
    fn f32_big_and_little_word_order() {
        let (big, little) = (pt(Ty::F32, WordOrder::Big), pt(Ty::F32, WordOrder::Little));
        assert_eq!(decode(&big, &[0x40A0, 0x0000]), 5.0);
        assert_eq!(decode(&little, &[0x0000, 0x40A0]), 5.0);
        assert_eq!(encode(&big, 5.0), Some(vec![0x40A0, 0]));
        assert_eq!(encode(&little, 5.0), Some(vec![0, 0x40A0]));
        for p in [&big, &little] {
            assert_eq!(decode(p, &encode(p, 3.3).unwrap()), f64::from(3.3f32));
            assert_eq!(encode(p, f64::NAN), None);
            assert_eq!(encode(p, f64::INFINITY), None);
            assert_eq!(encode(p, f64::NEG_INFINITY), None);
            assert_eq!(encode(p, 1e39), None, "past what a float32 holds");
            assert_eq!(encode(p, -1e39), None);
        }
        let int = |ty, order| pt(ty, order);
        let u = int(Ty::U16, WordOrder::Big);
        assert_eq!(encode(&u, 70000.0), None);
        assert_eq!(encode(&u, -1.0), None);
        assert_eq!(encode(&u, 65535.0), Some(vec![65535]));
        assert_eq!(encode(&u, 0.0), Some(vec![0]));
        assert_eq!(encode(&u, 2.4), Some(vec![2]), "the nearest whole number");
        assert_eq!(encode(&u, 2.6), Some(vec![3]));
        let i = int(Ty::I32, WordOrder::Big);
        assert_eq!(decode(&i, &encode(&i, -5.0).unwrap()), -5.0);
        assert_eq!(encode(&i, -5.0), Some(vec![0xFFFF, 0xFFFB]));
        assert_eq!(encode(&i, 2147483647.0), Some(vec![0x7FFF, 0xFFFF]));
        assert_eq!(encode(&i, 2147483648.0), None);
        assert_eq!(encode(&i, -2147483648.0), Some(vec![0x8000, 0]));
        assert_eq!(encode(&i, -2147483649.0), None);
        let u32l = int(Ty::U32, WordOrder::Little);
        assert_eq!(encode(&u32l, 4294967295.0), Some(vec![0xFFFF, 0xFFFF]));
        assert_eq!(encode(&u32l, 4294967296.0), None);
        assert_eq!(encode(&u32l, -1.0), None);
        assert_eq!(encode(&u32l, 65536.0), Some(vec![0, 1]));
        assert_eq!(decode(&u32l, &[0, 1]), 65536.0);
        let u32b = int(Ty::U32, WordOrder::Big);
        assert_eq!(decode(&u32b, &[1, 2]), 65538.0);
        let s = int(Ty::I16, WordOrder::Big);
        assert_eq!(encode(&s, -32768.0), Some(vec![0x8000]));
        assert_eq!(encode(&s, 32767.0), Some(vec![0x7FFF]));
        assert_eq!(encode(&s, 32768.0), None);
        assert_eq!(encode(&s, -32769.0), None);
        assert_eq!(decode(&s, &[0xFFFF]), -1.0);
        assert_eq!(decode(&u, &[0xFFFF]), 65535.0);
    }

    #[test]
    fn a_bit_is_zero_or_one_and_short_input_is_nan() {
        let b = pt(Ty::Bit, WordOrder::Big);
        assert_eq!(decode(&b, &[0]), 0.0);
        assert_eq!(decode(&b, &[7]), 1.0);
        assert_eq!(encode(&b, 0.0), Some(vec![0]));
        assert_eq!(encode(&b, -0.5), Some(vec![1]));
        assert_eq!(encode(&b, f64::NAN), None);
        for ty in [Ty::Bit, Ty::U16, Ty::I16, Ty::U32, Ty::I32, Ty::F32] {
            assert!(decode(&pt(ty, WordOrder::Big), &[]).is_nan(), "{ty:?}");
        }
        for ty in [Ty::U32, Ty::I32, Ty::F32] {
            assert!(decode(&pt(ty, WordOrder::Big), &[1]).is_nan(), "{ty:?}");
            assert_eq!(ty.words(), 2);
        }
        assert_eq!([Ty::Bit, Ty::U16, Ty::I16].map(Ty::words), [1, 1, 1]);
    }
}
