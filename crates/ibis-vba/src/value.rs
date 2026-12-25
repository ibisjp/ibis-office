// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use std::{borrow::Cow, collections::BTreeMap, rc::Rc, sync::Arc};

use rust_decimal::{
    Decimal,
    prelude::{FromPrimitive, ToPrimitive},
};

use crate::syntax::{Binary, RecordType, Type, Unary};
use crate::{ClassObject, ObjectHandle, VbaArray};

pub(crate) const VB_OBJECT_ERROR: i32 = -2_147_221_504;

pub(crate) fn builtin_constant(name: &str) -> Option<Value> {
    Some(match name {
        "vbcalgreg" => Value::Integer(0),
        "vbcalhijri" => Value::Integer(1),
        "vbempty" => Value::Integer(0),
        "vbnull" => Value::Integer(1),
        "vbbyte" => Value::Integer(17),
        "vbinteger" => Value::Integer(2),
        "vblong" => Value::Integer(3),
        "vblonglong" if cfg!(target_pointer_width = "64") => Value::Integer(20),
        "vbsingle" => Value::Integer(4),
        "vbdouble" => Value::Integer(5),
        "vbcurrency" => Value::Integer(6),
        "vbdate" => Value::Integer(7),
        "vbdecimal" => Value::Integer(14),
        "vbstring" => Value::Integer(8),
        "vbobject" => Value::Integer(9),
        "vbboolean" => Value::Integer(11),
        "vbvariant" => Value::Integer(12),
        "vberror" => Value::Integer(10),
        "vbdataobject" => Value::Integer(13),
        "vbuserdefinedtype" => Value::Integer(36),
        "vbbinarycompare" => Value::Integer(0),
        "vbtextcompare" => Value::Integer(1),
        "vbdatabasecompare" => Value::Integer(2),
        "vbusecompareoption" => Value::Integer(-1),
        "vbusesystem" | "vbusesystemdayofweek" => Value::Integer(0),
        "vbsunday" | "vbfirstjan1" => Value::Integer(1),
        "vbmonday" | "vbfirstfourdays" => Value::Integer(2),
        "vbtuesday" | "vbfirstfullweek" => Value::Integer(3),
        "vbwednesday" => Value::Integer(4),
        "vbthursday" => Value::Integer(5),
        "vbfriday" => Value::Integer(6),
        "vbsaturday" => Value::Integer(7),
        "vbgeneraldate" => Value::Integer(0),
        "vblongdate" => Value::Integer(1),
        "vbshortdate" => Value::Integer(2),
        "vblongtime" => Value::Integer(3),
        "vbshorttime" => Value::Integer(4),
        "vbusedefault" => Value::Integer(-2),
        "vbtrue" => Value::Integer(-1),
        "vbfalse" => Value::Integer(0),
        "vbarray" => Value::Integer(8192),
        "vbcr" => Value::Text("\r".into()),
        "vblf" => Value::Text("\n".into()),
        "vbcrlf" => Value::Text("\r\n".into()),
        "vbnewline" => Value::Text(
            if cfg!(windows) {
                "\r\n"
            } else if cfg!(target_os = "macos") {
                "\r"
            } else {
                "\n"
            }
            .into(),
        ),
        "vbnullchar" => Value::Text("\0".into()),
        "vbback" => Value::Text("\x08".into()),
        "vbtab" => Value::Text("\t".into()),
        "vbverticaltab" => Value::Text("\x0b".into()),
        "vbformfeed" => Value::Text("\x0c".into()),
        "vbnullstring" => Value::Text(String::new()),
        "vbobjecterror" => Value::Long(VB_OBJECT_ERROR),
        _ => Value::Long(match name {
            "vbblack" => 0,
            "vbred" => 0x0000ff,
            "vbgreen" => 0x00ff00,
            "vbyellow" => 0x00ffff,
            "vbblue" => 0xff0000,
            "vbmagenta" => 0xff00ff,
            "vbcyan" => 0xffff00,
            "vbwhite" => 0xffffff,
            "vbmodal" => 1,
            "vbmodeless" => 0,
            "vbhide" | "vbnormal" | "vbformcontrolmenu" => 0,
            "vbnormalfocus" | "vbreadonly" | "vbformcode" => 1,
            "vbminimizedfocus" | "vbhidden" | "vbappwindows" => 2,
            "vbmaximizedfocus" | "vbapptaskmanager" => 3,
            "vbnormalnofocus" | "vbsystem" | "vbformmdiform" => 4,
            "vbminimizednofocus" => 6,
            "vbvolume" => 8,
            "vbdirectory" => 16,
            "vbarchive" => 32,
            "vbalias" => 64,
            "vbuppercase" => 1,
            "vblowercase" => 2,
            "vbpropercase" => 3,
            "vbwide" => 4,
            "vbnarrow" => 8,
            "vbkatakana" => 16,
            "vbhiragana" => 32,
            "vbunicode" => 64,
            "vbfromunicode" => 128,
            "vbmethod" => 1,
            "vbget" => 2,
            "vblet" => 4,
            "vbset" => 8,
            _ => message_box_constant(name)
                .map(|(_, value)| value)
                .or_else(|| system_color_constant(name))
                .or_else(|| key_code(name.strip_prefix("vbkey")?))?,
        }),
    })
}

pub(crate) fn builtin_qualified_constant(namespace: &str, member: &str) -> Option<Value> {
    let belongs = match namespace {
        "constants" => {
            return match member {
                "vbback" | "vbcr" | "vbcrlf" | "vbformfeed" | "vblf" | "vbnewline"
                | "vbnullchar" | "vbnullstring" | "vbobjecterror" | "vbtab" | "vbverticaltab" => {
                    builtin_constant(member)
                }
                _ => None,
            };
        }
        "vbmsgboxstyle" | "vbmsgboxresult" => {
            let (containing_enum, value) = message_box_constant(member)?;
            return (namespace == containing_enum).then_some(Value::Long(value));
        }
        "colorconstants" => matches!(
            member,
            "vbblack"
                | "vbred"
                | "vbgreen"
                | "vbyellow"
                | "vbblue"
                | "vbmagenta"
                | "vbcyan"
                | "vbwhite"
        ),
        "keycodeconstants" => return key_code(member.strip_prefix("vbkey")?).map(Value::Long),
        "systemcolorconstants" => return system_color_constant(member).map(Value::Long),
        "formshowconstants" => matches!(member, "vbmodal" | "vbmodeless"),
        "vbappwinstyle" => matches!(
            member,
            "vbhide"
                | "vbnormalfocus"
                | "vbminimizedfocus"
                | "vbmaximizedfocus"
                | "vbnormalnofocus"
                | "vbminimizednofocus"
        ),
        "vbfileattribute" => matches!(
            member,
            "vbnormal"
                | "vbreadonly"
                | "vbhidden"
                | "vbsystem"
                | "vbvolume"
                | "vbdirectory"
                | "vbarchive"
                | "vbalias"
        ),
        "vbqueryclose" => matches!(
            member,
            "vbformcontrolmenu"
                | "vbformcode"
                | "vbappwindows"
                | "vbapptaskmanager"
                | "vbformmdiform"
        ),
        "vbvartype" => matches!(
            member,
            "vbempty"
                | "vbnull"
                | "vbinteger"
                | "vblong"
                | "vbsingle"
                | "vbdouble"
                | "vbcurrency"
                | "vbdate"
                | "vbstring"
                | "vbobject"
                | "vberror"
                | "vbboolean"
                | "vbvariant"
                | "vbdataobject"
                | "vbdecimal"
                | "vbbyte"
                | "vblonglong"
                | "vbuserdefinedtype"
                | "vbarray"
        ),
        "vbcalltype" => matches!(member, "vbmethod" | "vbget" | "vblet" | "vbset"),
        "vbcalendar" => matches!(member, "vbcalgreg" | "vbcalhijri"),
        "vbcomparemethod" => matches!(
            member,
            "vbusecompareoption" | "vbbinarycompare" | "vbtextcompare" | "vbdatabasecompare"
        ),
        "vbstrconv" => matches!(
            member,
            "vbuppercase"
                | "vblowercase"
                | "vbpropercase"
                | "vbwide"
                | "vbnarrow"
                | "vbkatakana"
                | "vbhiragana"
                | "vbunicode"
                | "vbfromunicode"
        ),
        "vbtristate" => matches!(member, "vbusedefault" | "vbtrue" | "vbfalse"),
        "vbdatetimeformat" => matches!(
            member,
            "vbgeneraldate" | "vblongdate" | "vbshortdate" | "vblongtime" | "vbshorttime"
        ),
        "vbdayofweek" => matches!(
            member,
            "vbusesystem"
                | "vbsunday"
                | "vbmonday"
                | "vbtuesday"
                | "vbwednesday"
                | "vbthursday"
                | "vbfriday"
                | "vbsaturday"
        ),
        "vbfirstweekofyear" => matches!(
            member,
            "vbusesystem"
                | "vbusesystemdayofweek"
                | "vbfirstjan1"
                | "vbfirstfourdays"
                | "vbfirstfullweek"
        ),
        _ => false,
    };
    if !belongs {
        return None;
    }
    match builtin_constant(member)? {
        Value::Integer(code) => Some(Value::Long(i32::from(code))),
        value @ Value::Long(_) => Some(value),
        _ => None,
    }
}

fn system_color_constant(name: &str) -> Option<i32> {
    let index = match name {
        "vbscrollbars" => 0x00,
        "vbdesktop" => 0x01,
        "vbactivetitlebar" => 0x02,
        "vbinactivetitlebar" => 0x03,
        "vbmenubar" => 0x04,
        "vbwindowbackground" => 0x05,
        "vbwindowframe" => 0x06,
        "vbmenutext" => 0x07,
        "vbwindowtext" => 0x08,
        "vbtitlebartext" => 0x09,
        "vbactiveborder" => 0x0a,
        "vbinactiveborder" => 0x0b,
        "vbapplicationworkspace" => 0x0c,
        "vbhighlight" => 0x0d,
        "vbhighlighttext" => 0x0e,
        "vbbuttonface" | "vb3dface" => 0x0f,
        "vbbuttonshadow" | "vb3dshadow" => 0x10,
        "vbgraytext" => 0x11,
        "vbbuttontext" => 0x12,
        "vbinactivecaptiontext" => 0x13,
        "vb3dhighlight" => 0x14,
        "vb3ddkshadow" => 0x15,
        "vb3dlight" => 0x16,
        "vbinfotext" => 0x17,
        "vbinfobackground" => 0x18,
        _ => return None,
    };
    Some(i32::MIN + index)
}

fn message_box_constant(name: &str) -> Option<(&'static str, i32)> {
    let button_result = match name {
        "vbok" => 1,
        "vbcancel" => 2,
        "vbabort" => 3,
        "vbretry" => 4,
        "vbignore" => 5,
        "vbyes" => 6,
        "vbno" => 7,
        _ => {
            return Some((
                "vbmsgboxstyle",
                match name {
                    "vbokonly" | "vbdefaultbutton1" | "vbapplicationmodal" => 0,
                    "vbokcancel" => 1,
                    "vbabortretryignore" => 2,
                    "vbyesnocancel" => 3,
                    "vbyesno" => 4,
                    "vbretrycancel" => 5,
                    "vbcritical" => 16,
                    "vbquestion" => 32,
                    "vbexclamation" => 48,
                    "vbinformation" => 64,
                    "vbdefaultbutton2" => 256,
                    "vbdefaultbutton3" => 512,
                    "vbdefaultbutton4" => 768,
                    "vbsystemmodal" => 4_096,
                    "vbmsgboxhelpbutton" => 16_384,
                    "vbmsgboxsetforeground" => 65_536,
                    "vbmsgboxright" => 524_288,
                    "vbmsgboxrtlreading" => 1_048_576,
                    _ => return None,
                },
            ));
        }
    };
    Some(("vbmsgboxresult", button_result))
}

fn key_code(name: &str) -> Option<i32> {
    if let [key] = name.as_bytes()
        && key.is_ascii_alphanumeric()
    {
        return Some(i32::from(key.to_ascii_uppercase()));
    }
    if let Some(numpad) = name.strip_prefix("numpad")
        && let [digit @ b'0'..=b'9'] = numpad.as_bytes()
    {
        return Some(96 + i32::from(digit - b'0'));
    }
    if let Some(function) = name.strip_prefix('f')
        && !function.starts_with('0')
        && function.bytes().all(|byte| byte.is_ascii_digit())
        && let Ok(number @ 1..=16) = function.parse::<i32>()
    {
        return Some(111 + number);
    }
    Some(match name {
        "lbutton" => 1,
        "rbutton" => 2,
        "cancel" => 3,
        "mbutton" => 4,
        "back" => 8,
        "tab" => 9,
        "clear" => 12,
        "return" => 13,
        "shift" => 16,
        "control" => 17,
        "menu" => 18,
        "pause" => 19,
        "capital" => 20,
        "escape" => 27,
        "space" => 32,
        "pageup" => 33,
        "pagedown" => 34,
        "end" => 35,
        "home" => 36,
        "left" => 37,
        "up" => 38,
        "right" => 39,
        "down" => 40,
        "select" => 41,
        "print" => 42,
        "execute" => 43,
        "snapshot" => 44,
        "insert" => 45,
        "delete" => 46,
        "help" => 47,
        "multiply" => 106,
        "add" => 107,
        "separator" => 108,
        "subtract" => 109,
        "decimal" => 110,
        "divide" => 111,
        "numlock" => 144,
        _ => return None,
    })
}

/// Values supported by the interpreter.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Empty,
    Null,
    Missing,
    Error(u16),
    Nothing,
    Byte(u8),
    Integer(i16),
    Long(i32),
    LongLong(i64),
    Single(f32),
    Double(f64),
    Currency(i64),
    Decimal(Decimal),
    Date(f64),
    Boolean(bool),
    Text(String),
    /// A VBA String with code units that cannot be represented in Rust UTF-8.
    Utf16(Vec<u16>),
    /// A VBA String whose last byte does not form a UTF-16 code unit.
    ByteString(Vec<u8>),
    Object(ObjectHandle),
    Instance(ClassObject),
    Array(Box<VbaArray>),
    /// A value of a VBA user-defined type.
    Record(VbaRecord),
}

#[derive(Clone, Debug, PartialEq)]
pub struct VbaRecord {
    pub(crate) layout: Arc<RecordType>,
    fields: Rc<BTreeMap<usize, Value>>,
}

impl VbaRecord {
    pub fn name(&self) -> &str { &self.layout.name }

    pub(crate) fn stored_fields(&self) -> impl Iterator<Item = (usize, &Value)> {
        self.fields.iter().map(|(&index, value)| (index, value))
    }

    pub(crate) fn read(&self, index: usize) -> Value {
        self.fields.get(&index).cloned().unwrap_or_else(|| Value::default_for(&self.layout.fields[index].1))
    }

    pub(crate) fn write(&mut self, index: usize, value: Value) {
        Rc::make_mut(&mut self.fields).insert(index, value);
    }
}

impl Value {
    /// Convert a system timestamp to a VBA Date in the system time zone.
    pub fn from_system_time(time: std::time::SystemTime) -> Result<Self, (u16, &'static str)> {
        crate::date::from_system_time(time).map(Self::Date)
    }

}

pub(crate) type Fault = (u16, &'static str);

pub(crate) const MAX_TEXT_BYTES: usize = 1024 * 1024;

pub(crate) const OVERFLOW: Fault = (6, "Overflow");
pub(crate) const MISMATCH: Fault = (13, "Type mismatch");
const NULL_USE: Fault = (94, "Invalid use of Null");
const ZERO: Fault = (11, "Division by zero");
const MISSING: Fault = (448, "Named argument not found");

fn checked_long(value: f64) -> Result<i32, Fault> {
    let value = value.round_ties_even();
    if (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&value) {
        Ok(value as i32)
    } else {
        Err(OVERFLOW)
    }
}

fn checked_long_long(value: f64) -> Result<i64, Fault> {
    let rounded = value.round_ties_even();
    // The positive endpoint is exclusive because i64::MAX rounds to 2^63 as f64.
    if ((i64::MIN as f64)..(-(i64::MIN as f64))).contains(&rounded) {
        Ok(rounded as i64)
    } else {
        Err(OVERFLOW)
    }
}

struct NumericText<'a> {
    digits: std::iter::Chain<std::str::Bytes<'a>, std::str::Bytes<'a>>,
    significant_places: i64,
    negative: bool,
}

impl<'a> NumericText<'a> {
    fn parse(text: &'a str) -> Result<Self, Fault> {
        let text = text.trim();
        let negative = text.starts_with('-');
        let text = text.strip_prefix(['-', '+']).unwrap_or(text);
        let (mantissa, exponent) =
            if let Some((mantissa, exponent)) = text.split_once(['d', 'D', 'e', 'E']) {
                let digits = exponent.strip_prefix(['-', '+']).unwrap_or(exponent);
                if digits.is_empty() || !digits.bytes().all(|digit| digit.is_ascii_digit()) {
                    return Err(MISMATCH);
                }
                let exponent = exponent.parse::<i64>().unwrap_or_else(|_| {
                    if exponent.starts_with('-') {
                        i64::MIN
                    } else {
                        i64::MAX
                    }
                });
                (mantissa, exponent)
            } else {
                (text, 0)
            };
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let mut digits = whole.bytes().chain(fraction.bytes());
        if whole.is_empty() && fraction.is_empty()
            || !digits.clone().all(|digit| digit.is_ascii_digit())
        {
            return Err(MISMATCH);
        }
        let leading_zeros = digits.clone().take_while(|digit| *digit == b'0').count();
        let significant_places = (whole.len() as i64)
            .saturating_add(exponent)
            .saturating_sub(leading_zeros as i64);
        if leading_zeros > 0 {
            digits.nth(leading_zeros - 1);
        }
        Ok(Self {
            digits,
            significant_places,
            negative,
        })
    }

    fn rounded_mantissa(&self, scale: u32) -> Result<i128, Fault> {
        let mut digits = self.digits.clone().peekable();
        let places = self.significant_places.saturating_add(i64::from(scale));
        if places < 0 || digits.peek().is_none() {
            return Ok(0);
        }
        // A VBA Decimal mantissa has at most 29 digits and fits within i128.
        if places > 29 {
            return Err(OVERFLOW);
        }
        let mut mantissa = 0_i128;
        for _ in 0..places {
            mantissa = mantissa * 10 + i128::from(digits.next().unwrap_or(b'0') - b'0');
        }
        if let Some(next) = digits.next()
            && (next > b'5'
                || next == b'5' && (mantissa % 2 != 0 || digits.any(|digit| digit != b'0')))
        {
            mantissa += 1;
        }
        Ok(if self.negative { -mantissa } else { mantissa })
    }

    fn rounded_i64(&self, scale: u32) -> Result<i64, Fault> {
        i64::try_from(self.rounded_mantissa(scale)?).map_err(|_| OVERFLOW)
    }

    fn currency_literal(&self) -> Result<i64, Fault> {
        // A Currency token must be in range before its fraction is rounded.
        let limit = if self.negative {
            b"9223372036854775808"
        } else {
            b"9223372036854775807"
        };
        if self.exceeds_magnitude(4, limit) {
            return Err(OVERFLOW);
        }
        self.rounded_i64(4)
    }

    fn exceeds_magnitude(&self, scale: u32, limit: &[u8]) -> bool {
        let places = self.significant_places.saturating_add(i64::from(scale));
        let mut digits = self.digits.clone().peekable();
        if places < limit.len() as i64 || digits.peek().is_none() {
            return false;
        }
        if places > limit.len() as i64 {
            return true;
        }
        let head = (0..limit.len()).map(|_| digits.next().unwrap_or(b'0'));
        let order = head.cmp(limit.iter().copied());
        order.is_gt() || order.is_eq() && digits.any(|digit| digit != b'0')
    }

    fn decimal(&self) -> Result<Decimal, Fault> {
        // Decimal's signed magnitude is limited to a 96-bit coefficient.
        if self.exceeds_magnitude(0, b"79228162514264337593543950335") {
            return Err(OVERFLOW);
        }
        let scale = (29 - self.significant_places.clamp(1, 29)) as u32;
        if let Ok(decimal) = Decimal::try_from_i128_with_scale(self.rounded_mantissa(scale)?, scale)
        {
            return Ok(decimal);
        }
        // Some 29-digit mantissas exceed 96 bits. One lower scale suffices unless
        // the integer part alone is already too large.
        let scale = scale.checked_sub(1).ok_or(OVERFLOW)?;
        Decimal::try_from_i128_with_scale(self.rounded_mantissa(scale)?, scale)
            .map_err(|_| OVERFLOW)
    }
}

fn checked_single(value: f64) -> Result<Value, Fault> {
    let value = value as f32;
    value
        .is_finite()
        .then_some(Value::Single(value))
        .ok_or(OVERFLOW)
}

fn parse_single(text: &str) -> Result<Value, Fault> {
    // Parse at the destination precision to avoid rounding a decimal twice.
    let value = text.trim().parse::<f32>().map_err(|_| MISMATCH)?;
    value
        .is_finite()
        .then_some(Value::Single(value))
        .ok_or(OVERFLOW)
}

fn checked_double(value: f64) -> Result<Value, Fault> {
    value
        .is_finite()
        .then_some(Value::Double(value))
        .ok_or(OVERFLOW)
}

fn fixed_to_float<T: std::str::FromStr>(value: Decimal) -> Result<T, Fault> {
    // Parsing the exact decimal rounds once to the destination's binary precision.
    value.to_string().parse().map_err(|_| OVERFLOW)
}

fn checked_decimal_sum(left: Decimal, right: Decimal) -> Option<Decimal> {
    let rounded = left.checked_add(right)?;
    if rounded.abs() == Decimal::MAX && left.is_sign_negative() == right.is_sign_negative() {
        // At the endpoint, rounding the scale can hide overflow by less than one unit.
        let whole_sum = left.trunc().abs().mantissa() + right.trunc().abs().mantissa();
        let budget = Decimal::MAX.mantissa() - whole_sum;
        let overflow = match budget {
            ..0 => true,
            0 => !left.fract().is_zero() || !right.fract().is_zero(),
            1 => left.fract().abs() > Decimal::ONE - right.fract().abs(),
            _ => false,
        };
        if overflow {
            return None;
        }
    }
    Some(rounded)
}

const DECIMAL_COEFFICIENT_BASE: u128 = 1 << 96;

fn maximum_decimal_product(coefficient: u128) -> (u128, u128) {
    // (BASE - 1) * coefficient = (coefficient - 1) * BASE + (BASE - coefficient).
    (coefficient - 1, DECIMAL_COEFFICIENT_BASE - coefficient)
}

fn checked_decimal_product(left: Decimal, right: Decimal) -> Option<Decimal> {
    let rounded = left.checked_mul(right)?;
    let scale = left.scale() + right.scale();
    if rounded.abs() == Decimal::MAX && scale <= 28 {
        // The coefficient product has up to 192 bits. Split each input into 48-bit
        // halves so each partial product and carry fits in u128.
        const HALF_BASE: u128 = 1 << 48;
        let left = left.mantissa().unsigned_abs();
        let right = right.mantissa().unsigned_abs();
        let (left_high, left_low) = (left / HALF_BASE, left % HALF_BASE);
        let (right_high, right_low) = (right / HALF_BASE, right % HALF_BASE);
        let cross = left_high * right_low + left_low * right_high;
        let low = left_low * right_low + (cross % HALF_BASE) * HALF_BASE;
        let high = left_high * right_high + cross / HALF_BASE + low / DECIMAL_COEFFICIENT_BASE;
        let product = (high, low % DECIMAL_COEFFICIENT_BASE);
        if product > maximum_decimal_product(10u128.pow(scale)) {
            return None;
        }
    }
    Some(rounded)
}

fn checked_decimal_division(left: Decimal, right: Decimal) -> Option<Decimal> {
    let rounded = left.checked_div(right)?;
    if rounded.abs() == Decimal::MAX {
        // Compare |left| against MAX * |right| exactly, with two 96-bit limbs.
        let mut low = left.mantissa().unsigned_abs();
        let mut high = 0;
        for _ in left.scale()..right.scale() {
            let scaled = low * 10;
            high = high * 10 + scaled / DECIMAL_COEFFICIENT_BASE;
            low = scaled % DECIMAL_COEFFICIENT_BASE;
        }
        let divisor = right.mantissa().unsigned_abs();
        if (high, low) > maximum_decimal_product(divisor) {
            return None;
        }
    }
    Some(rounded)
}

pub(crate) fn double_assignment_fault(
    operator: Binary,
    left: &Value,
    right: &Value,
) -> Option<(Value, Fault)> {
    let (Value::Double(left), Value::Double(right)) = (left, right) else {
        return None;
    };
    match operator {
        Binary::Divide if *right == 0. => Some((
            Value::Double(left / right),
            if *left == 0. { OVERFLOW } else { ZERO },
        )),
        Binary::Multiply
            if (left.is_infinite() && *right == 0.) || (right.is_infinite() && *left == 0.) =>
        {
            Some((Value::Double(left * right), OVERFLOW))
        }
        _ => None,
    }
}

pub(crate) fn literal(source: &str) -> Result<Value, Fault> {
    let suffix = source
        .as_bytes()
        .last()
        .copied()
        .filter(|value| b"%&#@!^".contains(value));
    let digits = if suffix.is_some() {
        &source[..source.len() - 1]
    } else {
        source
    };
    let radix = match digits.as_bytes() {
        [b'&', b'H' | b'h', ..] => Some(16),
        [b'&', b'O' | b'o', ..] => Some(8),
        _ => None,
    };
    if suffix == Some(b'^') {
        if !cfg!(target_pointer_width = "64") {
            return Err(MISMATCH);
        }
        return if let Some(radix) = radix {
            u64::from_str_radix(&digits[2..], radix).map(|value| Value::LongLong(value as i64))
        } else {
            digits.parse::<i64>().map(Value::LongLong)
        }
        .map_err(|_| OVERFLOW);
    }
    if let Some(radix) = radix {
        let value = u32::from_str_radix(&digits[2..], radix).map_err(|_| OVERFLOW)?;
        return match suffix {
            Some(b'&') => Ok(Value::Long(value as i32)),
            Some(b'%') if value <= u32::from(u16::MAX) => Ok(Value::Integer(value as i16)),
            None if value <= u32::from(u16::MAX) => Ok(Value::Integer(value as i16)),
            None => Ok(Value::Long(value as i32)),
            _ => Err(MISMATCH),
        };
    }
    if suffix == Some(b'@') {
        return NumericText::parse(digits)?
            .currency_literal()
            .map(Value::Currency);
    }
    let canonical = digits.replace(['D', 'd'], "E");
    // A value just outside the range can round to the largest finite binary value.
    if suffix == Some(b'!') {
        let parsed = parse_single(&canonical)?;
        if matches!(parsed, Value::Single(value) if value.abs() == f32::MAX)
            && NumericText::parse(digits)?
                .exceeds_magnitude(0, format!("{:.0}", f32::MAX).as_bytes())
        {
            return Err(OVERFLOW);
        }
        return Ok(parsed);
    }
    let value = canonical.parse::<f64>().map_err(|_| MISMATCH)?;
    if matches!(suffix, None | Some(b'#'))
        && value.abs() == f64::MAX
        && NumericText::parse(digits)?.exceeds_magnitude(0, format!("{:.0}", f64::MAX).as_bytes())
    {
        return Err(OVERFLOW);
    }
    match suffix {
        Some(b'%') => Value::Double(value).convert(&Type::Integer),
        Some(b'&') => Value::Double(value).convert(&Type::Long),
        Some(b'#') => checked_double(value),
        Some(_) => Err(MISMATCH),
        None if digits.bytes().all(|byte| byte.is_ascii_digit())
            && value <= f64::from(i16::MAX) =>
        {
            Ok(Value::Integer(value as i16))
        }
        None if digits.bytes().all(|byte| byte.is_ascii_digit())
            && value <= f64::from(i32::MAX) =>
        {
            Ok(Value::Long(value as i32))
        }
        None => checked_double(value),
    }
}

pub(crate) fn val(source: &str) -> Result<Value, Fault> {
    let compact: String = source
        .chars()
        .filter(|ch| !matches!(ch, ' ' | '\t' | '\n'))
        .collect();
    let (sign, digits) = match compact.as_bytes() {
        [b'-', ..] => (-1., &compact[1..]),
        [b'+', ..] => (1., &compact[1..]),
        _ => (1., compact.as_str()),
    };
    let bytes = digits.as_bytes();
    let radix = match bytes {
        [b'&', b'H' | b'h', ..] => Some(16),
        [b'&', b'O' | b'o', ..] => Some(8),
        _ => None,
    };
    if let Some(radix) = radix {
        let length = bytes[2..]
            .iter()
            .take_while(|&&ch| {
                if radix == 16 {
                    ch.is_ascii_hexdigit()
                } else {
                    matches!(ch, b'0'..=b'7')
                }
            })
            .count();
        if length == 0 {
            return Ok(Value::Double(0.));
        }
        let end = 2 + length;
        if bytes.get(end) == Some(&b'$') {
            return Err(MISMATCH);
        }
        let suffixed = bytes
            .get(end)
            .is_some_and(|suffix| b"%&#@!^$".contains(suffix));
        let end = end + usize::from(suffixed);
        return checked_double(sign * literal(&digits[..end])?.number()?);
    }

    let integer_len = bytes.iter().take_while(|ch| ch.is_ascii_digit()).count();
    let mut end = integer_len;
    if bytes.get(end) == Some(&b'.') {
        end += 1;
        end += bytes[end..]
            .iter()
            .take_while(|ch| ch.is_ascii_digit())
            .count();
    }
    if end == 0 || integer_len == 0 && end == 1 {
        return Ok(Value::Double(0.));
    }
    if matches!(bytes.get(end), Some(b'e' | b'E' | b'd' | b'D')) {
        let exp = end + 1;
        let exp = exp + usize::from(matches!(bytes.get(exp), Some(b'+' | b'-')));
        let length = bytes[exp..]
            .iter()
            .take_while(|ch| ch.is_ascii_digit())
            .count();
        if length != 0 {
            end = exp + length;
        }
    }
    let suffix = bytes
        .get(end)
        .copied()
        .filter(|suffix| b"%&#@!^$".contains(suffix));
    let number = format!("{}{}", if sign < 0. { "-" } else { "" }, &digits[..end]);
    let value = literal(&number)?.number()?;
    if suffix.is_some_and(|suffix| b"%&^".contains(&suffix)) && value.fract() != 0. {
        return Err(MISMATCH);
    }
    let number = match suffix {
        Some(b'$') => return Err(MISMATCH),
        Some(b'^') if cfg!(target_pointer_width = "64") => {
            if let Ok(integer) = number.parse::<i64>() {
                integer as f64
            } else {
                checked_long_long(value)? as f64
            }
        }
        Some(suffix) => literal(&format!("{number}{}", char::from(suffix)))?.number()?,
        None => value,
    };
    checked_double(number)
}

impl Value {
    /// Convert an Automation date serial, provided it is in VBA's Date range.
    pub fn from_date_serial(serial: f64) -> Option<Self> {
        crate::date::validate(serial).ok().map(Self::Date)
    }

    /// Read the UTC date of an ISO 8601 document property as an Automation Date.
    pub fn from_iso_document_date(text: &str) -> Option<Self> {
        crate::date::from_iso_document_date(text).map(Self::Date)
    }

    /// Serialize an Automation Date as an ISO 8601 document property at UTC.
    pub fn to_iso_document_date(&self) -> Option<String> {
        let Self::Date(serial) = self else {
            return None;
        };
        crate::date::to_iso_document_date(*serial)
    }

    /// Formats an Automation Date using the operating system's regional conventions.
    pub fn date_as_system_text(&self) -> Option<String> {
        let Self::Date(serial) = self else {
            return None;
        };
        let locale = crate::collation::system_locale(None);
        let regional = crate::regional::Regional::from_system_locale(locale.as_ref());
        crate::date::format_datetime(*serial, 0, &regional).ok()
    }

    /// Convert a number to a four-place VBA Currency, if it fits.
    pub fn from_currency_number(number: f64) -> Option<Self> {
        Self::Double(number).convert(&Type::Currency).ok()
    }

    /// Construct a Decimal from its signed Automation mantissa and scale.
    pub fn from_decimal_parts(mantissa: i128, scale: u32) -> Option<Self> {
        Decimal::try_from_i128_with_scale(mantissa, scale)
            .ok()
            .map(Self::Decimal)
    }

    /// Convert a numeric VBA scalar to the floating-point format used for worksheet cells.
    pub fn worksheet_number(&self) -> Option<f64> {
        match self {
            Self::Byte(_)
            | Self::Integer(_)
            | Self::Long(_)
            | Self::LongLong(_)
            | Self::Single(_)
            | Self::Double(_)
            | Self::Currency(_)
            | Self::Decimal(_)
            | Self::Date(_) => self.number().ok().filter(|value| value.is_finite()),
            _ => None,
        }
    }

    pub(crate) fn is_object(&self) -> bool {
        matches!(self, Self::Object(_) | Self::Nothing | Self::Instance(_))
    }

    pub(crate) fn type_code(&self) -> i16 {
        match self {
            Self::Empty => 0,
            Self::Null => 1,
            Self::Byte(_) => 17,
            Self::Integer(_) => 2,
            Self::Long(_) => 3,
            Self::LongLong(_) => 20,
            Self::Single(_) => 4,
            Self::Double(_) => 5,
            Self::Currency(_) => 6,
            Self::Date(_) => 7,
            Self::Decimal(_) => 14,
            Self::Text(_) | Self::Utf16(_) | Self::ByteString(_) => 8,
            Self::Object(_) | Self::Nothing | Self::Instance(_) => 9,
            Self::Boolean(_) => 11,
            Self::Missing | Self::Error(_) => 10,
            Self::Array(array) => array.type_code(),
            Self::Record(_) => 36,
        }
    }

    pub(crate) fn default_for(kind: &Type) -> Self {
        match kind {
            Type::Variant => Self::Empty,
            Type::Object | Type::Class(_) => Self::Nothing,
            Type::Record(layout) => Self::Record(VbaRecord { layout: Arc::clone(layout), fields: Rc::default() }),
            Type::Byte => Self::Byte(0),
            Type::Integer => Self::Integer(0),
            Type::Long => Self::Long(0),
            Type::LongLong => Self::LongLong(0),
            Type::Single => Self::Single(0.),
            Type::Double => Self::Double(0.),
            Type::Currency => Self::Currency(0),
            Type::Date => Self::Date(0.),
            Type::Boolean => Self::Boolean(false),
            Type::String => Self::Text(String::new()),
            Type::FixedString(length) => Self::Text("\0".repeat(*length)),
            Type::Array(element, bounds) => {
                Self::Array(Box::new(VbaArray::new(*element.clone(), bounds.clone())))
            }
        }
    }

    pub(crate) fn number(&self) -> Result<f64, Fault> {
        match self {
            Self::Empty => Ok(0.),
            Self::Null => Err(NULL_USE),
            Self::Missing => Err(MISSING),
            Self::Error(_) | Self::Utf16(_) | Self::ByteString(_) => Err(MISMATCH),
            Self::Object(_) | Self::Nothing | Self::Instance(_) | Self::Array(_) | Self::Record(_) => Err(MISMATCH),
            Self::Byte(value) => Ok(f64::from(*value)),
            Self::Integer(value) => Ok(f64::from(*value)),
            Self::Single(value) => Ok(f64::from(*value)),
            Self::Long(value) => Ok(f64::from(*value)),
            Self::LongLong(value) => Ok(*value as f64),
            Self::Double(value) => Ok(*value),
            Self::Currency(value) if value.unsigned_abs() <= 1 << 53 => Ok(*value as f64 / 10_000.),
            Self::Currency(value) => fixed_to_float(Decimal::new(*value, 4)),
            Self::Decimal(value) => fixed_to_float(*value),
            Self::Date(value) => Ok(*value),
            Self::Boolean(value) => Ok(if *value { -1. } else { 0. }),
            Self::Text(value) => {
                let number = value.trim().parse::<f64>().map_err(|_| MISMATCH)?;
                number.is_finite().then_some(number).ok_or(OVERFLOW)
            }
        }
    }

    pub fn text(&self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Null => "Null".into(),
            Self::Missing => "Error 448".into(),
            Self::Error(code) => format!("Error {code}"),
            Self::Nothing => "Nothing".into(),
            Self::Byte(value) => value.to_string(),
            Self::Integer(value) => value.to_string(),
            Self::Single(value) => value.to_string(),
            Self::Long(value) => value.to_string(),
            Self::LongLong(value) => value.to_string(),
            Self::Double(value) => value.to_string(),
            Self::Currency(value) => Decimal::new(*value, 4).normalize().to_string(),
            Self::Decimal(value) => value.normalize().to_string(),
            Self::Date(value) => crate::date::text(*value),
            Self::Boolean(true) => "True".into(),
            Self::Boolean(false) => "False".into(),
            Self::Text(value) => value.clone(),
            Self::Utf16(units) => String::from_utf16_lossy(units),
            Self::ByteString(_) => String::from_utf16_lossy(&self.utf16()),
            Self::Object(_) => "Object".into(),
            Self::Instance(instance) => instance.class_name().into(),
            Self::Array(array) => array.type_name(),
            Self::Record(record) => record.name().into(),
        }
    }

    pub(crate) fn floating_coercion_text(&self, decimal_separator: &str) -> Option<String> {
        let (number, significant_digits) = match self {
            Self::Single(number) => (f64::from(*number), 7),
            Self::Double(number) => (*number, 15),
            _ => return None,
        };
        if number == 0. {
            return Some("0".into());
        }
        if !number.is_finite() {
            return None;
        }
        let magnitude = number.abs();
        if magnitude < 10_f64.powi(significant_digits) {
            if !matches!(self, Self::Double(_)) || magnitude < 1. {
                return None;
            }
            // Normal Double notation allows at most 15 integer and fractional digits.
            let integer_digits = (magnitude as u64).ilog10() as usize + 1;
            let fractional_digits = significant_digits as usize - integer_digits;
            let fixed = format!("{number:.fractional_digits$}");
            if fractional_digits != 0 {
                let trimmed = fixed.trim_end_matches('0').trim_end_matches('.');
                return Some(trimmed.replace('.', decimal_separator));
            }
            if fixed.trim_start_matches('-').len() <= significant_digits as usize {
                return Some(fixed);
            }
            // Rounding carried into an additional integral digit.
        }
        // The declared floating-point subtype limits the integral digits printed normally.
        let rounded = format!("{:.*E}", significant_digits as usize - 1, number);
        let (mantissa, exponent) = rounded.split_once('E').expect("finite VBA number");
        let exponent: i32 = exponent.parse().expect("valid scientific exponent");
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        let mut output = mantissa.replace('.', decimal_separator);
        output.push_str(&format!("E{exponent:+}"));
        Some(output)
    }

    /// Construct a string from VBA code units, preserving unpaired surrogates.
    pub fn from_utf16(units: Vec<u16>) -> Self {
        String::from_utf16(&units).map_or_else(|_| Self::Utf16(units), Self::Text)
    }

    /// Construct a VBA String from its raw little-endian BSTR bytes.
    pub fn from_string_bytes(bytes: Vec<u8>) -> Self {
        let (units, remainder) = bytes.as_chunks::<2>();
        if remainder.is_empty() {
            Self::from_utf16(units.iter().copied().map(u16::from_le_bytes).collect())
        } else {
            Self::ByteString(bytes)
        }
    }

    pub(crate) fn string_bytes(&self) -> Cow<'_, [u8]> {
        match self {
            Self::ByteString(bytes) => Cow::Borrowed(bytes),
            _ => Cow::Owned(
                self.utf16()
                    .iter()
                    .copied()
                    .flat_map(u16::to_le_bytes)
                    .collect(),
            ),
        }
    }

    pub(crate) fn string_byte_len(&self) -> usize {
        match self {
            Self::ByteString(bytes) => bytes.len(),
            _ => self.utf16().len() * 2,
        }
    }

    pub(crate) fn utf16(&self) -> Cow<'_, [u16]> {
        match self {
            Self::Utf16(units) => Cow::Borrowed(units),
            Self::ByteString(bytes) => Cow::Owned(
                bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .copied()
                    .map(u16::from_le_bytes)
                    .collect(),
            ),
            Self::Text(text) => Cow::Owned(text.encode_utf16().collect()),
            value => Cow::Owned(value.text().encode_utf16().collect()),
        }
    }

    pub(crate) fn is_string(&self) -> bool {
        matches!(self, Self::Text(_) | Self::Utf16(_) | Self::ByteString(_))
    }

    pub(crate) fn string_order(
        &self,
        other: &Self,
        text: Option<&crate::collation::TextCollator>,
    ) -> std::cmp::Ordering {
        if let (Self::Text(left), Self::Text(right)) = (self, other) {
            return crate::collation::compare(left, right, text);
        }
        let trailing = |value: &Self| match value {
            Self::ByteString(bytes) => bytes.as_chunks::<2>().1.first().copied(),
            _ => None,
        };
        crate::collation::compare_utf16(&self.utf16(), &other.utf16(), text)
            .then_with(|| trailing(self).cmp(&trailing(other)))
    }

    pub(crate) fn truth(&self) -> Result<bool, Fault> {
        if let Self::Text(text) = self {
            if text == "#TRUE#" || text.eq_ignore_ascii_case("true") {
                return Ok(true);
            }
            if text == "#FALSE#" || text.eq_ignore_ascii_case("false") {
                return Ok(false);
            }
        }
        Ok(self.number()? != 0.)
    }

    pub(crate) fn convert_explicitly(self, kind: &Type) -> Result<Self, Fault> {
        match (self, kind) {
            (
                Self::Error(code),
                Type::Byte
                | Type::Integer
                | Type::Long
                | Type::LongLong
                | Type::Single
                | Type::Double
                | Type::Boolean,
            ) => Self::Long(i32::from(code)).convert(kind),
            (value @ Self::Error(_), Type::String) => Ok(Self::Text(value.text())),
            (Self::LongLong(value), Type::Single) => Ok(Self::Single(value as f32)),
            (
                Self::LongLong(value),
                Type::Byte | Type::Integer | Type::Long | Type::Double | Type::Boolean,
            ) => Self::Double(value as f64).convert(kind),
            (value, _) => value.convert(kind),
        }
    }

    /// Apply the VBA assignment conversion for an Integer-valued host property.
    pub fn into_integer(self) -> Result<i16, (u16, &'static str)> {
        self.convert(&Type::Integer).map(|value| {
            let Self::Integer(integer) = value else {
                unreachable!("Integer conversion returns an Integer")
            };
            integer
        })
    }

    /// Apply the VBA assignment conversion for a Long-valued host property.
    pub fn into_long(self) -> Result<i32, (u16, &'static str)> {
        self.convert(&Type::Long).map(|value| {
            let Self::Long(integer) = value else {
                unreachable!("Long conversion returns a Long")
            };
            integer
        })
    }

    pub(crate) fn convert(self, kind: &Type) -> Result<Self, Fault> {
        if self == Self::Null && *kind != Type::Variant {
            return Err(NULL_USE);
        }
        if self == Self::Missing && *kind != Type::Variant {
            return Err(MISSING);
        }
        match kind {
            Type::Record(expected) if matches!(&self, Self::Record(record) if record.layout == *expected) => Ok(self),
            Type::Record(_) => Err(MISMATCH),
            _ if matches!(self, Self::Record(_)) => Err(MISMATCH),
            Type::Variant => Ok(self),
            Type::Byte
            | Type::Integer
            | Type::Long
            | Type::Single
            | Type::Double
            | Type::Boolean
                if matches!(self, Self::LongLong(_)) =>
            {
                Err(MISMATCH)
            }
            _ if matches!(self, Self::Error(_)) => Err(MISMATCH),
            Type::Array(element, bounds)
                if **element == Type::Byte && bounds.is_empty() && self.is_string() =>
            {
                let bytes: Vec<_> = self
                    .string_bytes()
                    .iter()
                    .copied()
                    .take(MAX_TEXT_BYTES + 1)
                    .map(Self::Byte)
                    .collect();
                if bytes.len() > MAX_TEXT_BYTES {
                    return Err((14, "VBA byte array exceeds the conversion limit"));
                }
                Ok(Self::Array(Box::new(VbaArray::from_typed_values(
                    Type::Byte,
                    0,
                    bytes,
                ))))
            }
            Type::Array(element, bounds)
                if bounds.is_empty()
                    && matches!(&self, Self::Array(array) if array.element == **element) =>
            {
                Ok(self)
            }
            Type::Array(..) => Err(MISMATCH),
            Type::String | Type::FixedString(_) if let Self::Array(array) = self => {
                Self::from_string_bytes(array.to_byte_string()?).convert(kind)
            }
            Type::Object if self.is_object() => Ok(self),
            Type::Class(name)
                if self == Self::Nothing
                    || matches!(&self, Self::Instance(instance) if instance.class_name() == name) =>
            {
                Ok(self)
            }
            Type::Object | Type::Class(_) => Err(MISMATCH),
            Type::Byte if let Self::Boolean(value) = self => {
                Ok(Self::Byte(if value { 255 } else { 0 }))
            }
            Type::Byte => u8::try_from(self.as_long()?)
                .map(Self::Byte)
                .map_err(|_| OVERFLOW),
            Type::Integer => i16::try_from(self.as_long()?)
                .map(Self::Integer)
                .map_err(|_| OVERFLOW),
            Type::Long if matches!(self, Self::Decimal(_)) => {
                checked_long(self.number()?).map(Self::Long)
            }
            Type::Long => self.as_long().map(Self::Long),
            Type::LongLong => self.as_long_long().map(Self::LongLong),
            Type::Single => match self {
                Self::Currency(value) => fixed_to_float(Decimal::new(value, 4)).map(Self::Single),
                Self::Decimal(value) => fixed_to_float(value).map(Self::Single),
                Self::Text(value) => parse_single(&value),
                _ => checked_single(self.number()?),
            },
            Type::Double if matches!(self, Self::Double(_)) => Ok(self),
            Type::Double => checked_double(self.number()?),
            Type::Currency => self.as_currency().map(Self::Currency),
            Type::Date => self.as_date().map(Self::Date),
            Type::Boolean => self.truth().map(Self::Boolean),
            Type::String if self.is_string() => Ok(self),
            Type::String => Ok(Self::Text(
                self.floating_coercion_text(".")
                    .unwrap_or_else(|| self.text()),
            )),
            Type::FixedString(length) => {
                let mut units = self.utf16().into_owned();
                units.resize(*length, u16::from(b' '));
                Ok(Self::from_utf16(units))
            }
        }
    }

    fn as_long(&self) -> Result<i32, Fault> {
        match self {
            Self::Decimal(_) | Self::Currency(_) => {
                self.as_decimal()?.round_dp(0).to_i32().ok_or(OVERFLOW)
            }
            Self::Text(text) => {
                i32::try_from(NumericText::parse(text)?.rounded_i64(0)?).map_err(|_| OVERFLOW)
            }
            _ => checked_long(self.number()?),
        }
    }

    fn as_long_long(&self) -> Result<i64, Fault> {
        match self {
            Self::LongLong(value) => Ok(*value),
            Self::Decimal(_) | Self::Currency(_) => {
                self.as_decimal()?.round_dp(0).to_i64().ok_or(OVERFLOW)
            }
            Self::Text(text) => NumericText::parse(text)?.rounded_i64(0),
            _ => checked_long_long(self.number()?),
        }
    }

    fn integral_type(&self) -> bool {
        matches!(
            self,
            Self::Byte(_)
                | Self::Integer(_)
                | Self::Long(_)
                | Self::LongLong(_)
                | Self::Boolean(_)
                | Self::Empty
        )
    }

    fn long_long_binary(&self, operator: Binary, other: &Self) -> Result<Self, Fault> {
        let left = self.as_long_long()?;
        let right = other.as_long_long()?;
        let computed = match operator {
            Binary::Equal => return Ok(Self::Boolean(left == right)),
            Binary::NotEqual => return Ok(Self::Boolean(left != right)),
            Binary::Less => return Ok(Self::Boolean(left < right)),
            Binary::LessEqual => return Ok(Self::Boolean(left <= right)),
            Binary::Greater => return Ok(Self::Boolean(left > right)),
            Binary::GreaterEqual => return Ok(Self::Boolean(left >= right)),
            Binary::And => Some(left & right),
            Binary::Or => Some(left | right),
            Binary::Xor => Some(left ^ right),
            Binary::Eqv => Some(!(left ^ right)),
            Binary::Imp => Some(!left | right),
            Binary::Add => left.checked_add(right),
            Binary::Subtract => left.checked_sub(right),
            Binary::Multiply => left.checked_mul(right),
            Binary::IntegerDivide | Binary::Mod if right == 0 => return Err(ZERO),
            Binary::IntegerDivide => left.checked_div(right),
            // An unrepresentable quotient can still have a representable remainder.
            Binary::Mod => Some(left.wrapping_rem(right)),
            _ => return Err(MISMATCH),
        };
        computed.map(Self::LongLong).ok_or(OVERFLOW)
    }

    fn as_date(&self) -> Result<f64, Fault> {
        let serial = match self {
            Self::Text(text) => crate::date::parse(text).or_else(|error| {
                if error == MISMATCH {
                    self.number()
                } else {
                    Err(error)
                }
            })?,
            _ => self.number()?,
        };
        crate::date::validate(serial)
    }

    fn as_decimal(&self) -> Result<Decimal, Fault> {
        Ok(match self {
            Self::Empty => Decimal::ZERO,
            Self::Byte(value) => Decimal::from(*value),
            Self::Integer(value) => Decimal::from(*value),
            Self::Long(value) => Decimal::from(*value),
            Self::LongLong(value) => Decimal::from(*value),
            Self::Boolean(value) => Decimal::from(-i32::from(*value)),
            Self::Currency(value) => Decimal::new(*value, 4),
            Self::Single(value) => Decimal::from_f32(*value).ok_or(OVERFLOW)?,
            Self::Double(value) | Self::Date(value) => Decimal::from_f64(*value).ok_or(OVERFLOW)?,
            Self::Decimal(value) => *value,
            Self::Text(text) => {
                let text = text.trim();
                // Only the VBA numeric parser may round digits beyond Decimal's precision.
                match Decimal::from_str_exact(text) {
                    Ok(_) if text.contains('_') => return Err(MISMATCH),
                    Ok(value) => value,
                    Err(_) => NumericText::parse(text)?.decimal()?,
                }
            }
            Self::Null => return Err(NULL_USE),
            Self::Missing => return Err(MISSING),
            _ => return Err(MISMATCH),
        })
    }

    pub(crate) fn decimal(self) -> Result<Self, Fault> {
        self.as_decimal().map(Self::Decimal)
    }

    pub(crate) fn format_fixed(&self, digits: u32, percent: bool) -> Result<String, Fault> {
        self.format_scaled_fixed(digits, if percent { 2 } else { 0 })
    }

    pub(crate) fn format_scaled_fixed(&self, digits: u32, exponent: i32) -> Result<String, Fault> {
        let needs_wider_scale = digits > Decimal::MAX_SCALE
            && matches!(
                self,
                Self::Single(_)
                    | Self::Double(_)
                    | Self::Date(_)
                    | Self::Text(_)
                    | Self::Utf16(_)
                    | Self::ByteString(_)
            );
        if !needs_wider_scale
            && let Ok(number) = self.as_decimal()
            && exponent.unsigned_abs() <= Decimal::MAX_SCALE
            && let Some(number) = {
                let scale = Decimal::from(10u128.pow(exponent.unsigned_abs()));
                if exponent < 0 {
                    number.checked_div(scale)
                } else {
                    number.checked_mul(scale)
                }
            }
            && (!number.is_zero() || exponent == 0 || self.number()? == 0.0)
        {
            let rounded = number.round_dp_with_strategy(
                digits.min(Decimal::MAX_SCALE),
                rust_decimal::RoundingStrategy::MidpointAwayFromZero,
            );
            let precision = digits as usize;
            return Ok(format!("{rounded:.precision$}"));
        }
        let number = self.number()?;
        if !number.is_finite() {
            return Err(OVERFLOW);
        }
        let precision = digits as usize;
        if exponent != 0 || needs_wider_scale {
            // Shift the source digits directly when a floating scale may overflow
            // or when the picture needs more places than Decimal can preserve.
            let exact = crate::format_picture::exact_number_text(self);
            let binary = exact.is_none();
            let text = exact.unwrap_or_else(|| match self {
                Self::Single(number) => number.to_string(),
                _ => number.to_string(),
            });
            let mut result = crate::format_picture::exact_fixed(&text, precision, exponent);
            if binary && !result.parse::<f64>().is_ok_and(f64::is_finite) {
                return Err(OVERFLOW);
            }
            if number < 0.0 {
                result.insert(0, '-');
            }
            return Ok(result);
        }
        Ok(format!("{number:.precision$}"))
    }

    fn currency_value(value: Decimal) -> Result<i64, Fault> {
        let mut rounded = value.round_dp(4);
        rounded.rescale(4);
        if rounded.scale() != 4 {
            return Err(OVERFLOW);
        }
        i64::try_from(rounded.mantissa()).map_err(|_| OVERFLOW)
    }

    fn as_currency(&self) -> Result<i64, Fault> {
        match self {
            Self::Text(text) => NumericText::parse(text)?.rounded_i64(4),
            // Keep the original binary value until the four-place Currency rounding.
            Self::Single(value) => {
                Self::currency_value(Decimal::from_f32_retain(*value).ok_or(OVERFLOW)?)
            }
            Self::Double(value) | Self::Date(value) => {
                Self::currency_value(Decimal::from_f64_retain(*value).ok_or(OVERFLOW)?)
            }
            _ => Self::currency_value(self.as_decimal()?),
        }
    }

    fn fixed_point_binary(&self, operator: Binary, right: &Self) -> Result<Option<Self>, Fault> {
        use Binary::*;
        let decimal = matches!(self, Self::Decimal(_)) || matches!(right, Self::Decimal(_));
        let currency = matches!(self, Self::Currency(_)) || matches!(right, Self::Currency(_));
        if !decimal
            && (!currency || matches!(self, Self::Date(_)) || matches!(right, Self::Date(_)))
        {
            return Ok(None);
        }
        let currency_promotes =
            |value: &Self| matches!(value, Self::Single(_) | Self::Double(_) | Self::Text(_));
        let divides_as_double = |value: &Self| {
            matches!(
                value,
                Self::Double(_)
                    | Self::Date(_)
                    | Self::Text(_)
                    | Self::Utf16(_)
                    | Self::ByteString(_)
            )
        };
        if matches!(operator, Divide) && (divides_as_double(self) || divides_as_double(right)) {
            return Ok(None);
        }
        let currency_result = match operator {
            Add | Subtract | Equal | NotEqual | Less | LessEqual | Greater | GreaterEqual => true,
            Multiply => !currency_promotes(self) && !currency_promotes(right),
            _ => false,
        };
        let comparison = matches!(
            operator,
            Equal | NotEqual | Less | LessEqual | Greater | GreaterEqual
        );
        if !(matches!(operator, Add | Subtract | Multiply | Divide) || comparison)
            || !decimal && !currency_result
        {
            return Ok(None);
        }
        let coerce = |value: &Self| {
            if decimal {
                value.as_decimal()
            } else {
                value.as_currency().map(|raw| Decimal::new(raw, 4))
            }
        };
        let left = coerce(self)?;
        let right = coerce(right)?;
        let value = match operator {
            Equal => return Ok(Some(Self::Boolean(left == right))),
            NotEqual => return Ok(Some(Self::Boolean(left != right))),
            Less => return Ok(Some(Self::Boolean(left < right))),
            LessEqual => return Ok(Some(Self::Boolean(left <= right))),
            Greater => return Ok(Some(Self::Boolean(left > right))),
            GreaterEqual => return Ok(Some(Self::Boolean(left >= right))),
            Add if decimal => checked_decimal_sum(left, right),
            Subtract if decimal => checked_decimal_sum(left, -right),
            Add => left.checked_add(right),
            Subtract => left.checked_sub(right),
            Multiply if decimal => checked_decimal_product(left, right),
            Multiply => left.checked_mul(right),
            Divide if right.is_zero() => return Err(ZERO),
            Divide => checked_decimal_division(left, right),
            _ => unreachable!(),
        }
        .ok_or(OVERFLOW)?;
        if decimal {
            Ok(Some(Self::Decimal(value)))
        } else {
            // Currency arithmetic overflows if the exact result is out of range.
            if value < Decimal::new(i64::MIN, 4) || value > Decimal::new(i64::MAX, 4) {
                return Err(OVERFLOW);
            }
            Self::currency_value(value).map(Self::Currency).map(Some)
        }
    }

    pub(crate) fn integral_part(self, floor: bool) -> Result<Self, Fault> {
        match self {
            Self::Null | Self::Byte(_) | Self::Integer(_) | Self::Long(_) | Self::LongLong(_) => {
                Ok(self)
            }
            Self::Single(number) => Ok(Self::Single(if floor {
                number.floor()
            } else {
                number.trunc()
            })),
            Self::Currency(number) => {
                let decimal = Decimal::new(number, 4);
                Self::currency_value(if floor {
                    decimal.floor()
                } else {
                    decimal.trunc()
                })
                .map(Self::Currency)
            }
            Self::Decimal(number) => Ok(Self::Decimal(if floor {
                number.floor()
            } else {
                number.trunc()
            })),
            Self::Date(number) => crate::date::validate(if floor {
                number.floor()
            } else {
                number.trunc()
            })
            .map(Self::Date),
            Self::Double(_) | Self::Text(_) => {
                let number = self.number()?;
                checked_double(if floor {
                    number.floor()
                } else {
                    number.trunc()
                })
            }
            value => value.convert(&Type::Integer),
        }
    }

    pub(crate) fn absolute(self) -> Result<Self, Fault> {
        match self {
            Self::Null | Self::Byte(_) => Ok(self),
            Self::Currency(value) => value.checked_abs().map(Self::Currency).ok_or(OVERFLOW),
            Self::Decimal(value) => Ok(Self::Decimal(value.abs())),
            Self::Empty => Ok(Self::Integer(0)),
            Self::Boolean(value) => Ok(Self::Integer(i16::from(value))),
            Self::Integer(value) => value.checked_abs().map(Self::Integer).ok_or(OVERFLOW),
            Self::Long(value) => value.checked_abs().map(Self::Long).ok_or(OVERFLOW),
            Self::LongLong(value) => value.checked_abs().map(Self::LongLong).ok_or(OVERFLOW),
            Self::Single(value) => checked_single(f64::from(value.abs())),
            value => checked_double(value.number()?.abs()),
        }
    }

    pub(crate) fn sign(self) -> Result<Self, Fault> {
        if self == Self::Null {
            return Ok(Self::Null);
        }
        let value = self.number()?;
        match value.partial_cmp(&0.) {
            Some(std::cmp::Ordering::Less) => Ok(Self::Integer(-1)),
            Some(std::cmp::Ordering::Equal) => Ok(Self::Integer(0)),
            Some(std::cmp::Ordering::Greater) => Ok(Self::Integer(1)),
            None => Err(MISMATCH),
        }
    }

    pub(crate) fn unary_with_variant(self, operator: Unary, variant: bool) -> Result<Self, Fault> {
        if self == Self::Null {
            return Ok(Self::Null);
        }
        if matches!(self, Self::Error(_)) {
            return Err(MISMATCH);
        }
        match operator {
            Unary::Keep => Ok(self),
            Unary::Negate => match self {
                Self::Currency(value) => value.checked_neg().map(Self::Currency).ok_or(OVERFLOW),
                Self::Decimal(value) => Ok(Self::Decimal(-value)),
                Self::Date(value) => match crate::date::validate(-value) {
                    Ok(serial) => Ok(Self::Date(serial)),
                    Err(_) if variant => checked_double(-value),
                    Err(fault) => Err(fault),
                },
                Self::Byte(value) => Ok(Self::Integer(-i16::from(value))),
                Self::Single(value) => Ok(Self::Single(-value)),
                Self::Integer(value) => {
                    Self::arithmetic_integer(-f64::from(value), Type::Integer, variant)
                }
                Self::Long(value) => {
                    Self::arithmetic_integer(-f64::from(value), Type::Long, variant)
                }
                Self::LongLong(value) => value.checked_neg().map(Self::LongLong).ok_or(OVERFLOW),
                Self::Boolean(value) => Ok(Self::Integer(i16::from(value))),
                Self::Empty => Ok(Self::Integer(0)),
                _ => checked_double(-self.number()?),
            },
            Unary::Not => match self {
                Self::Byte(value) => Ok(Self::Byte(!value)),
                Self::Boolean(value) => Ok(Self::Boolean(!value)),
                Self::Integer(value) => Ok(Self::Integer(!value)),
                Self::Empty => Ok(Self::Integer(-1)),
                Self::LongLong(value) => Ok(Self::LongLong(!value)),
                value => Ok(Self::Long(!value.as_long()?)),
            },
        }
    }

    pub(crate) fn binary(self, operator: Binary, right: Self) -> Result<Self, Fault> {
        self.binary_with_variant(operator, right, [false, false], None)
    }

    pub(crate) fn binary_with_variant(
        self,
        operator: Binary,
        right: Self,
        variants: [bool; 2],
        text: Option<&crate::collation::TextCollator>,
    ) -> Result<Self, Fault> {
        use Binary::*;
        let promote = variants[0] || variants[1];
        if variants == [true, true] {
            use std::cmp::Ordering;
            let order = match (&self, &right) {
                (string, value) if string.is_string() && value.is_numeric_subtype() => {
                    Some(Ordering::Greater)
                }
                (value, string) if string.is_string() && value.is_numeric_subtype() => {
                    Some(Ordering::Less)
                }
                _ => None,
            };
            if let Some(order) = order {
                let comparison = match operator {
                    Equal => Some(order.is_eq()),
                    NotEqual => Some(!order.is_eq()),
                    Less => Some(order.is_lt()),
                    LessEqual => Some(!order.is_gt()),
                    Greater => Some(order.is_gt()),
                    GreaterEqual => Some(!order.is_lt()),
                    _ => None,
                };
                if let Some(comparison) = comparison {
                    return Ok(Self::Boolean(comparison));
                }
            }
        }
        if !matches!(operator, Concat)
            && (matches!(self, Self::Array(_)) || matches!(right, Self::Array(_)))
        {
            return Err(MISMATCH);
        }
        if self == Self::Missing || right == Self::Missing {
            return Err(MISSING);
        }
        if matches!(self, Self::Error(_)) || matches!(right, Self::Error(_)) {
            return match (self, right) {
                (Self::Error(left), Self::Error(right)) => {
                    let order = left.cmp(&right);
                    let result = match operator {
                        Equal => order.is_eq(),
                        NotEqual => !order.is_eq(),
                        Less => order.is_lt(),
                        LessEqual => !order.is_gt(),
                        Greater => order.is_gt(),
                        GreaterEqual => !order.is_lt(),
                        _ => return Err(MISMATCH),
                    };
                    Ok(Self::Boolean(result))
                }
                _ => Err(MISMATCH),
            };
        }
        if matches!(operator, Concat) {
            let bytes_as_string = |value: Self| {
                if matches!(value, Self::Array(_)) {
                    value.convert(&Type::String)
                } else {
                    Ok(value)
                }
            };
            let left = bytes_as_string(self)?;
            let right = bytes_as_string(right)?;
            if left == Self::Null && right == Self::Null {
                return Ok(Self::Null);
            }
            if matches!(left, Self::Utf16(_) | Self::ByteString(_))
                || matches!(right, Self::Utf16(_) | Self::ByteString(_))
            {
                let mut bytes = if left == Self::Null {
                    Vec::new()
                } else {
                    left.string_bytes().into_owned()
                };
                if right != Self::Null {
                    bytes.extend_from_slice(&right.string_bytes());
                }
                return Ok(Self::from_string_bytes(bytes));
            }
            let mut left = if left == Self::Null {
                String::new()
            } else {
                left.text()
            };
            if right != Self::Null {
                left.push_str(&right.text());
            }
            return Ok(Self::Text(left));
        }
        if self == Self::Null || right == Self::Null {
            return self.binary_with_null(operator, &right);
        }
        if matches!(operator, Like) {
            if self.is_object() || right.is_object() {
                return Err(MISMATCH);
            }
            return crate::like_pattern::matches(&self, &right, text).map(Self::Boolean);
        }
        if let Some(result) = self.fixed_point_binary(operator, &right)? {
            return Ok(result);
        }
        if (matches!(self, Self::LongLong(_)) || matches!(right, Self::LongLong(_)))
            && match operator {
                And | Or | Xor | Eqv | Imp | IntegerDivide | Mod => true,
                Add | Subtract | Multiply => self.integral_type() && right.integral_type(),
                Equal | NotEqual | Less | LessEqual | Greater | GreaterEqual => {
                    (self.integral_type() || matches!(self, Self::Text(_)))
                        && (right.integral_type() || matches!(right, Self::Text(_)))
                }
                _ => false,
            }
        {
            return self.long_long_binary(operator, &right);
        }
        if matches!(operator, IntegerDivide | Mod) {
            return self.integer_quotient(operator, &right, promote);
        }
        if matches!(operator, And | Or | Xor | Eqv | Imp) {
            let left = self.as_long()?;
            let other = right.as_long()?;
            let value = match operator {
                And => left & other,
                Or => left | other,
                Xor => left ^ other,
                Eqv => !(left ^ other),
                Imp => !left | other,
                _ => unreachable!(),
            };
            return if matches!(self, Self::Boolean(_)) && matches!(right, Self::Boolean(_)) {
                Ok(Self::Boolean(value != 0))
            } else if matches!((&self, &right), (Self::Byte(_), Self::Byte(_))) {
                Ok(Self::Byte(value as u8))
            } else if matches!(
                self,
                Self::Byte(_) | Self::Integer(_) | Self::Boolean(_) | Self::Empty
            ) && matches!(
                right,
                Self::Byte(_) | Self::Integer(_) | Self::Boolean(_) | Self::Empty
            ) {
                Ok(Self::Integer(value as i16))
            } else {
                Ok(Self::Long(value))
            };
        }
        if matches!(
            operator,
            Equal | NotEqual | Less | LessEqual | Greater | GreaterEqual
        ) {
            let order = match (&self, &right) {
                (Self::Date(_), _) | (_, Self::Date(_)) => self
                    .as_date()?
                    .partial_cmp(&right.as_date()?)
                    .ok_or(MISMATCH)?,
                (left, right)
                    if (left.is_string() || *left == Self::Empty)
                        && (right.is_string() || *right == Self::Empty) =>
                {
                    left.string_order(right, text)
                }
                (Self::Single(_), other) | (other, Self::Single(_))
                    if !matches!(other, Self::Long(_) | Self::LongLong(_)) =>
                {
                    let Self::Single(left) = checked_single(self.number()?)? else {
                        unreachable!();
                    };
                    let Self::Single(right) = checked_single(right.number()?)? else {
                        unreachable!();
                    };
                    left.partial_cmp(&right).ok_or(OVERFLOW)?
                }
                (Self::Byte(_), Self::Byte(_) | Self::Text(_) | Self::Empty)
                | (Self::Text(_) | Self::Empty, Self::Byte(_)) => {
                    let comparison = |value: &Self| {
                        u8::try_from(checked_long(value.number()?)?).map_err(|_| OVERFLOW)
                    };
                    comparison(&self)?.cmp(&comparison(&right)?)
                }
                _ => self
                    .number()?
                    .partial_cmp(&right.number()?)
                    .ok_or(OVERFLOW)?,
            };
            return Ok(Self::Boolean(match operator {
                Equal => order.is_eq(),
                NotEqual => !order.is_eq(),
                Less => order.is_lt(),
                LessEqual => !order.is_gt(),
                Greater => order.is_gt(),
                GreaterEqual => !order.is_lt(),
                _ => unreachable!(),
            }));
        }
        if matches!(operator, Add)
            && let (Self::Text(left), Self::Text(right)) = (&self, &right)
        {
            return Ok(Self::Text(format!("{left}{right}")));
        }
        if matches!(operator, Add) && self.is_string() && right.is_string() {
            let mut bytes = self.string_bytes().into_owned();
            bytes.extend_from_slice(&right.string_bytes());
            return Ok(Self::from_string_bytes(bytes));
        }
        let left = self.number()?;
        let other = right.number()?;
        let calculation = match operator {
            Add => left + other,
            Subtract => left - other,
            Multiply => left * other,
            Divide => {
                if other == 0. {
                    return Err(
                        if left == 0.
                            && (right != Self::Empty
                                || !matches!(
                                    self,
                                    Self::Single(_)
                                        | Self::Double(_)
                                        | Self::Text(_)
                                        | Self::Date(_)
                                ))
                        {
                            OVERFLOW
                        } else {
                            ZERO
                        },
                    );
                }
                left / other
            }
            Power if left == 0. && other < 0. => {
                return Err((5, "Invalid procedure call or argument"));
            }
            Power => return checked_double(left.powf(other)),
            _ => unreachable!(),
        };
        if matches!(operator, Add | Subtract)
            && (matches!(self, Self::Date(_)) || matches!(right, Self::Date(_)))
            && !(matches!(operator, Subtract)
                && matches!((&self, &right), (Self::Date(_), Self::Date(_))))
        {
            return match crate::date::validate(calculation) {
                Ok(serial) => Ok(Self::Date(serial)),
                Err(_) if promote => checked_double(calculation),
                Err(fault) => Err(fault),
            };
        }
        if (matches!(self, Self::Single(_)) || matches!(right, Self::Single(_)))
            && matches!(
                self,
                Self::Single(_) | Self::Byte(_) | Self::Integer(_) | Self::Boolean(_) | Self::Empty
            )
            && matches!(
                right,
                Self::Single(_) | Self::Byte(_) | Self::Integer(_) | Self::Boolean(_) | Self::Empty
            )
        {
            if matches!(operator, Add | Subtract) {
                let limit = f64::from(f32::MAX);
                let addend = if matches!(operator, Subtract) {
                    -other
                } else {
                    other
                };
                // Even the Double intermediate can round a tiny sum back to the limit.
                let exceeds_limit = calculation.abs() > limit
                    || (left.abs() == limit || addend.abs() == limit)
                        && left != 0.
                        && addend != 0.
                        && left.is_sign_negative() == addend.is_sign_negative();
                if exceeds_limit {
                    return if promote {
                        checked_double(calculation)
                    } else {
                        Err(OVERFLOW)
                    };
                }
            }
            if promote && !((calculation as f32).is_finite()) {
                return checked_double(calculation);
            }
            return checked_single(calculation);
        }
        if matches!(operator, Divide) {
            return checked_double(calculation);
        }
        if matches!(operator, Add | Subtract | Multiply)
            && self.integral_type()
            && right.integral_type()
        {
            let effective = match (&self, &right) {
                (Self::Long(_), _) | (_, Self::Long(_)) => Type::Long,
                (Self::Byte(_), Self::Byte(_) | Self::Empty) | (Self::Empty, Self::Byte(_)) => {
                    Type::Byte
                }
                _ => Type::Integer,
            };
            return Self::arithmetic_integer(calculation, effective, promote);
        }
        if matches!((&self, &right), (Self::Byte(_), Self::Byte(_))) {
            return Self::arithmetic_integer(calculation, Type::Byte, promote);
        }
        if matches!(self, Self::Byte(_)) || matches!(right, Self::Byte(_)) {
            return match (&self, &right) {
                (Self::Long(_), _) | (_, Self::Long(_)) => {
                    Self::arithmetic_integer(calculation, Type::Long, promote)
                }
                (Self::Integer(_) | Self::Boolean(_) | Self::Empty, _)
                | (_, Self::Integer(_) | Self::Boolean(_) | Self::Empty) => {
                    Self::arithmetic_integer(calculation, Type::Integer, promote)
                }
                _ => checked_double(calculation),
            };
        }
        if matches!(self, Self::Integer(_)) && matches!(right, Self::Integer(_)) {
            return Self::arithmetic_integer(calculation, Type::Integer, promote);
        }
        if matches!(self, Self::Integer(_) | Self::Long(_))
            && matches!(right, Self::Integer(_) | Self::Long(_))
        {
            return Self::arithmetic_integer(calculation, Type::Long, promote);
        }
        checked_double(calculation)
    }

    fn integer_quotient(
        &self,
        operator: Binary,
        right: &Self,
        promote: bool,
    ) -> Result<Self, Fault> {
        let kind = match (self, right) {
            (Self::Byte(_), Self::Byte(_)) => Type::Byte,
            (Self::Byte(_), Self::Empty) | (Self::Empty, Self::Byte(_)) => Type::Integer,
            (Self::Long(_), _) | (_, Self::Long(_)) => Type::Long,
            (Self::Boolean(_) | Self::Integer(_), _) => Type::Integer,
            (left, right) if left.integral_type() && right.integral_type() => Type::Integer,
            _ => Type::Long,
        };
        // Let-coerce the input before computing the result. Use a wider intermediate
        // so a quotient beyond the effective type can follow Variant promotion rules.
        let integer = |value: &Self| {
            let value = value.as_long()?;
            if kind == Type::Integer && i16::try_from(value).is_err() {
                return Err(OVERFLOW);
            }
            Ok(i64::from(value))
        };
        let left = integer(self)?;
        let right = integer(right)?;
        if right == 0 {
            return Err(ZERO);
        }
        let result = if matches!(operator, Binary::IntegerDivide) {
            left / right
        } else {
            left % right
        };
        Self::arithmetic_integer(result as f64, kind, promote)
    }

    fn binary_with_null(&self, operator: Binary, right: &Self) -> Result<Self, Fault> {
        use Binary::{And, Eqv, Imp, Or, Xor};

        if !matches!(operator, And | Or | Xor | Eqv | Imp) {
            return Ok(Self::Null);
        }
        let left_is_null = *self == Self::Null;
        let operand = if left_is_null { right } else { self };
        if *operand == Self::Null {
            return Ok(Self::Null);
        }
        let bits = match operand {
            Self::LongLong(value) => *value,
            _ => i64::from(operand.as_long()?),
        };
        let result = match operator {
            And if bits == 0 => 0,
            Or if *operand != Self::Boolean(false) => bits,
            Imp if left_is_null && bits != 0 => bits,
            Imp if !left_is_null && bits != -1 => !bits,
            _ => return Ok(Self::Null),
        };
        Ok(match operand {
            Self::Boolean(_) => Self::Boolean(result != 0),
            Self::Byte(_) => Self::Byte(result as u8),
            Self::Integer(_) | Self::Empty => Self::Integer(result as i16),
            Self::LongLong(_) => Self::LongLong(result),
            _ => Self::Long(result as i32),
        })
    }

    pub(crate) fn is_numeric_subtype(&self) -> bool {
        matches!(
            self,
            Self::Byte(_)
                | Self::Integer(_)
                | Self::Long(_)
                | Self::LongLong(_)
                | Self::Single(_)
                | Self::Double(_)
                | Self::Currency(_)
                | Self::Decimal(_)
        )
    }

    fn arithmetic_integer(value: f64, kind: Type, promote: bool) -> Result<Self, Fault> {
        let initial = Self::Double(value).convert(&kind);
        if !promote || initial != Err(OVERFLOW) {
            return initial;
        }
        if kind == Type::Byte
            && let Ok(integer) = Self::Double(value).convert(&Type::Integer)
        {
            return Ok(integer);
        }
        checked_long(value)
            .map(Self::Long)
            .or_else(|_| checked_double(value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qualified_vba_color_keys_and_form_constants_keep_native_numeric_values() {
        let module = crate::parse_module(
            r#"
Option Explicit
Const Background As Long = VBA.SystemColorConstants.vbWindowBackground
Const SaveKey As Long = KeyCodeConstants.vbKeyS

Sub Main()
    Dim mode As VBA.FormShowConstants
    Dim closeMode As VbQueryClose, attributes As VBA.VbFileAttribute, windowStyle As VbAppWinStyle
    mode = FormShowConstants.vbModeless
    closeMode = VBA.VbQueryClose.vbFormCode
    attributes = VbFileAttribute.vbHidden Or vbReadOnly
    windowStyle = VBA.VbAppWinStyle.vbMinimizedNoFocus
    Debug.Print VBA.ColorConstants.vbBlue, VBA.KeyCodeConstants.vbKeyF12, SaveKey
    Debug.Print Hex$(Background), Hex$(vb3DFace), Hex$(VBA.SystemColorConstants.vbButtonShadow)
    Debug.Print mode, VarType(mode), VBA.FormShowConstants.vbModal, vbModal
    Debug.Print closeMode, attributes, windowStyle, VarType(closeMode), VarType(attributes), VarType(windowStyle)
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            [
                "16711680\t123\t83",
                "80000005\t8000000F\t80000010",
                "0\t3\t1\t1",
                "1\t3\t6\t3\t3\t3"
            ]
        );
        assert!(crate::parse_module("Const Invalid = VBA.SystemColorConstants.vbBlue\n").is_err());
        assert!(crate::parse_module("Const Invalid = VBA.KeyCodeConstants.vbModal\n").is_err());
    }

    #[test]
    fn vba_constants_module_accepts_qualified_constants_without_leaking_enums() {
        let module = crate::parse_module(
            r#"
Option Explicit
Const Eol As String = VBA.Constants.vbCrLf
Const NullUnit As String = Constants.vbNullChar
Sub Main()
    Debug.Print Len(Eol), AscW(NullUnit), AscW(Constants.vbBack), AscW(VBA.Constants.vbTab)
    Debug.Print VBA.Constants.vbObjectError, VarType(VBA.Constants.vbObjectError), VarType(Constants.vbLf)
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["2\t0\t8\t9", "-2147221504\t3\t8"]
        );
        assert!(crate::parse_module("Const Invalid = VBA.Constants.vbTextCompare\n").is_err());
    }

    #[test]
    fn builtin_control_strings_preserve_code_units_and_platform_newlines() {
        let module = crate::parse_module(
            r#"
Option Explicit
Const LineEnding As String = VBA.vbNewLine
Const ControlText As String = vbBack & VBA.vbNullChar & vbVerticalTab & VBA.vbFormFeed
Sub Main()
    Debug.Print Len(LineEnding), AscW(LineEnding), AscW(Right$(LineEnding, 1))
    Debug.Print Len(ControlText), AscW(Left$(ControlText, 1)), AscW(Mid$(ControlText, 2, 1)), AscW(Mid$(ControlText, 3, 1)), AscW(Right$(ControlText, 1))
    Debug.Print Len(vbNullChar), LenB(vbNullChar), Len(vbNullString), InStr(1, "a" & VBA.vbNullChar & "b", vbNullChar)
End Sub
"#,
        )
        .unwrap();
        let newline = if cfg!(windows) {
            "2\t13\t10"
        } else if cfg!(target_os = "macos") {
            "1\t13\t13"
        } else {
            "1\t10\t10"
        };
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            [newline, "4\t8\t0\t11\t12", "1\t2\t0\t2"]
        );
    }

    #[test]
    fn qualified_builtin_enums_work_in_constants_and_intrinsic_arguments() {
        let module = crate::parse_module(
            r#"
Option Explicit
Private Const ArrayCurrency As Long = VBA.VbVarType.vbArray Or VbVarType.vbCurrency
Sub UseEnums()
    Debug.Print ArrayCurrency, VbCallType.vbGet, VBA.VbCalendar.vbCalHijri
    Debug.Print StrComp("A", "a", VBA.VbCompareMethod.vbTextCompare)
    Debug.Print StrConv("DEF", VbStrConv.vbLowerCase), VBA.VbTriState.vbUseDefault
    Debug.Print VBA.VbDateTimeFormat.vbShortTime, Weekday(#1/1/2024#, VbDayOfWeek.vbMonday)
    Debug.Print VBA.VbFirstWeekOfYear.vbFirstFourDays, VbVarType.vbUserDefinedType, VBA.VbVarType.vbDataObject
    Debug.Print VarType(VBA.VbDayOfWeek.vbMonday), VarType(vbMonday)
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("UseEnums", &[])
                .unwrap()
                .immediate_output,
            ["8198\t2\t1", "0", "def\t-2", "4\t1", "2\t36\t13", "3\t2"]
        );
        assert!(crate::parse_module("Const Wrong = VBA.VbCalendar.vbTextCompare\n").is_err());
        assert_eq!(
            builtin_qualified_constant("vbcomparemethod", "vbdatabasecompare"),
            Some(Value::Long(2))
        );
        assert_eq!(
            builtin_qualified_constant("vbvartype", "vblonglong"),
            cfg!(target_pointer_width = "64").then_some(Value::Long(20))
        );
    }

    #[test]
    fn converts_longlong_to_single_without_rounding_through_double() {
        let lower = 1_i64 << 62;
        let gap = 1_i64 << 39;
        let midpoint = lower + gap / 2;
        for (input, expected) in [
            (midpoint - 1, lower),
            (midpoint, lower),
            (midpoint + 1, lower + gap),
            (-midpoint - 1, -lower - gap),
        ] {
            assert_eq!(
                Value::LongLong(input).convert_explicitly(&Type::Single),
                Ok(Value::Single(expected as f32))
            );
        }
    }
}
