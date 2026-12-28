//! `config.toml`.

#[derive(Debug, PartialEq)]
pub struct Settings {
    /// Bar over the pressure outside.
    pub pressure: f32,
    /// How many times slower than real the ball gets round again.
    pub slow: f32,
    /// Times the real depth.
    pub strength: f32,
    /// The shader makes the side that was hit flat. Else the whole ball gets shorter.
    pub flat: bool,
}

impl Settings {
    pub const DEFAULT: Self = Self {
        pressure: 0.8,
        slow: 8.0,
        strength: 1.0,
        flat: true,
    };

    pub fn parse(text: &str, log: &mut dyn FnMut(&str)) -> Self {
        let table: toml::Table = text
            .trim_start_matches('\u{feff}')
            .parse()
            .unwrap_or_else(|e| {
                log(&format!("config.toml: {e}"));
                toml::Table::new()
            });
        let flat = match table.get("flat") {
            None => Self::DEFAULT.flat,
            Some(value) => value.as_bool().unwrap_or_else(|| {
                log("config.toml: flat must be true or false");
                Self::DEFAULT.flat
            }),
        };
        let mut number = |key: &str, default: f32, min: f32, max: f32| {
            let Some(value) = table.get(key) else {
                return default;
            };
            let number = value.as_float().or(value.as_integer().map(|i| i as f64));
            match number.map(|v| v as f32) {
                Some(v) if (min..=max).contains(&v) => v,
                Some(v) if !v.is_nan() => {
                    log(&format!("config.toml: {key} must be {min} to {max}"));
                    v.clamp(min, max)
                }
                _ => {
                    log(&format!("config.toml: {key} must be a number"));
                    default
                }
            }
        };
        Self {
            pressure: number("pressure", Self::DEFAULT.pressure, 0.6, 1.1),
            slow: number("slow", Self::DEFAULT.slow, 1.0, 40.0),
            strength: number("strength", Self::DEFAULT.strength, 0.0, 2.0),
            flat,
        }
    }
}
