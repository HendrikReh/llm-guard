//! Checked scalar types. Legacy report and rule wire shapes stay unchanged.
use super::*;
use serde::Deserializer;

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum InvalidValue {
    #[error("invalid identifier (expected 1–128 bytes without control characters)")]
    Identifier,
    #[error("expected a finite number in 0..=100")]
    Range,
    #[error("expected 0..=10000 hundredths of a point")]
    FixedRange,
    #[error("expected medium < high within 0..=10000 hundredths")]
    FixedThresholds,
    #[error("invalid UTF-8 byte span")]
    Span,
    #[error("expected medium < high within 0..=100")]
    Thresholds,
    #[error("invalid budget or scoring factor")]
    Budget,
}

macro_rules! checked {
    ($name:ident, $raw:ty, $error:ident, $valid:expr) => {
        #[derive(Debug, Clone, PartialEq, Serialize)]
        #[serde(transparent)]
        pub struct $name($raw);
        impl $name {
            pub fn new(value: $raw) -> Result<Self, InvalidValue> {
                if ($valid)(&value) {
                    Ok(Self(value))
                } else {
                    Err(InvalidValue::$error)
                }
            }
            pub fn get(&self) -> &$raw {
                &self.0
            }
            pub fn into_inner(self) -> $raw {
                self.0
            }
        }
        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                Self::new(<$raw>::deserialize(d)?).map_err(serde::de::Error::custom)
            }
        }
    };
}

pub(super) fn valid_id(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 128 && !s.contains(char::is_control)
}
checked!(RuleId, String, Identifier, |s: &String| valid_id(s)
    && !s.starts_with('_'));
checked!(RuleFamily, String, Identifier, |s: &String| valid_id(s));
checked!(Weight, f32, Range, |v: &f32| (0.0..=100.0).contains(v));
checked!(Score, f32, Range, |v: &f32| (0.0..=100.0).contains(v));
checked!(ByteSpan, Span, Span, |s: &Span| s.0 < s.1);
checked!(InputLimit, usize, Budget, |v: &usize| *v > 0
    && *v <= isize::MAX as usize);
// Zero explicitly requests an aggregate-only report.
checked!(FindingLimit, usize, Budget, |v: &usize| *v
    <= isize::MAX as usize / std::mem::size_of::<Finding>());

impl Default for FindingLimit {
    fn default() -> Self {
        Self(100)
    }
}

impl RuleId {
    /// Legacy pack convention. Canonical packs can supply an independent family.
    pub fn legacy_family(&self) -> Result<RuleFamily, InvalidValue> {
        RuleFamily::new(
            self.0
                .split_once('_')
                .map_or(&*self.0, |p| p.0)
                .to_ascii_uppercase(),
        )
    }
}
impl ByteSpan {
    pub fn in_text(text: &str, span: Span) -> Result<Self, InvalidValue> {
        let span = Self::new(span)?;
        text.get(span.0 .0..span.0 .1).ok_or(InvalidValue::Span)?;
        Ok(span)
    }
}
impl RiskThresholds {
    pub fn new(medium: f32, high: f32) -> Result<Self, InvalidValue> {
        Score::new(medium)?;
        Score::new(high)?;
        if medium >= high {
            return Err(InvalidValue::Thresholds);
        }
        Ok(Self { medium, high })
    }
    pub fn medium(&self) -> f32 {
        self.medium
    }
    pub fn high(&self) -> f32 {
        self.high
    }
}
impl RiskConfig {
    pub fn validate(&self) -> Result<(), InvalidValue> {
        RiskThresholds::new(self.thresholds.medium, self.thresholds.high)?;
        InputLimit::new(self.baseline_chars)?;
        if !(0.0..=1.0).contains(&self.family_dampening)
            || !self.max_length_factor.is_finite()
            || !(0.0..=self.max_length_factor).contains(&self.min_length_factor)
        {
            return Err(InvalidValue::Budget);
        }
        Ok(())
    }
}

// Decode into the public compatibility structs only after checking invariants.
macro_rules! decode_checked {
    ($name:ident, $check:expr, $($field:ident:$ty:ty),+) => {
        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D:Deserializer<'de>>(d:D)->Result<Self,D::Error>{
                #[derive(Deserialize)]
                struct Wire { $($field:$ty),+ }
                let Wire{$($field),+}=Wire::deserialize(d)?;
                let item=Self{$($field),+};
                ($check)(&item).map_err(serde::de::Error::custom)?;
                Ok(item)
            }
        }
    };
}
decode_checked!(RiskThresholds, |t:&RiskThresholds|RiskThresholds::new(t.medium,t.high), medium:f32,high:f32);
decode_checked!(RiskConfig,RiskConfig::validate, thresholds:RiskThresholds,baseline_chars:usize,min_length_factor:f32,max_length_factor:f32,family_dampening:f32);
decode_checked!(Rule,Rule::validate,id:String,description:String,kind:RuleKind,pattern:String,weight:f32,window:Option<usize>);
decode_checked!(Finding,Finding::validate,rule_id:String,span:Span,excerpt:String,weight:f32);

pub(super) fn score<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    Ok(Score::deserialize(d)?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    proptest! {
        #[test]
        fn reject_invalid_values(a in 0usize..100000, weight in any::<f32>(), medium in 0f32..100.0) {
            prop_assert!(ByteSpan::new((a+1,a)).is_err());
            prop_assert!(RiskThresholds::new(medium,medium/2.).is_err());
            prop_assert_eq!(Weight::new(weight).is_ok(),(0.0..=100.0).contains(&weight));
            prop_assert!(FindingLimit::new(usize::MAX-a).is_err());
        }
    }
    #[test]
    fn wire_values_are_checked() {
        for n in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(Weight::new(n).is_err());
        }
        assert!(InputLimit::new(0).is_err());
        assert!(ByteSpan::in_text("🦀", (1, 4)).is_err());
        assert!(ByteSpan::in_text("🦀", (0, 4)).is_ok());
        let rule = Rule::new("F_ONE", "test", RuleKind::Keyword, "example", 5., None).unwrap();
        let mut v = serde_json::to_value(rule).unwrap();
        let good: Rule = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(serde_json::to_value(good).unwrap(), v);
        v["weight"] = 101.into();
        assert!(serde_json::from_value::<Rule>(v).is_err());
        let mut config = serde_json::to_value(RiskConfig::default()).unwrap();
        config["thresholds"]["high"] = 10.into();
        assert!(serde_json::from_value::<RiskConfig>(config).is_err());
    }
}
