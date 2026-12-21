//! The unit table. Aliases are lowercase (matching is case-insensitive), and an alias that is
//! just the lowercased canonical name is left out. No alias contains "pi": the editor turns
//! the typed letters "pi" into "π".

use super::{Dims, Temp};

pub(super) struct Entry {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub dims: Dims,
    /// Factors to SI base units; empty when the whole factor is exactly 1.
    pub factors: &'static [(&'static str, i32)],
    pub temp: Option<Temp>,
}

const MASS: Dims = [1, 0, 0, 0, 0, 0];
const LENGTH: Dims = [0, 1, 0, 0, 0, 0];
const AREA: Dims = [0, 2, 0, 0, 0, 0];
const VOLUME: Dims = [0, 3, 0, 0, 0, 0];
const TIME: Dims = [0, 0, 1, 0, 0, 0];
const SPEED: Dims = [0, 1, -1, 0, 0, 0];
const ENERGY: Dims = [1, 2, -2, 0, 0, 0];
const POWER: Dims = [1, 2, -3, 0, 0, 0];
const PRESSURE: Dims = [1, -1, -2, 0, 0, 0];
const RATIO: Dims = [0; 6];
const ACTIVITY: Dims = [0, 0, 0, 0, 1, 0];
const HEAD: Dims = [0, 0, 0, 0, 0, 1];
const TEMPERATURE: Dims = [0, 0, 0, 1, 0, 0];

/// `e!(name, [aliases], dims)` is a unit whose factor is exactly 1;
/// `e!(name, [aliases], dims, "factor")` has one decimal factor.
macro_rules! e {
    ($name:expr, [$($alias:expr),*], $dims:expr) => {
        Entry { name: $name, aliases: &[$($alias),*], dims: $dims, factors: &[], temp: None }
    };
    ($name:expr, [$($alias:expr),*], $dims:expr, $factor:expr) => {
        Entry { name: $name, aliases: &[$($alias),*], dims: $dims, factors: &[($factor, 1)], temp: None }
    };
}

pub(super) static TABLE: &[Entry] = &[
    // Mass
    e!("kg", ["kgs", "kilogram", "kilograms"], MASS),
    e!("g", ["gram", "grams", "gm"], MASS, "0.001"),
    e!("mg", ["milligram", "milligrams"], MASS, "0.000001"),
    e!(
        "mcg",
        ["µg", "ug", "microgram", "micrograms"],
        MASS,
        "0.000000001"
    ),
    e!("lb", ["lbs", "pound", "pounds"], MASS, "0.45359237"),
    e!("oz", ["ounce", "ounces"], MASS, "0.028349523125"),
    e!(
        "ton",
        ["tons", "short ton", "short tons", "tn"],
        MASS,
        "907.18474"
    ),
    e!(
        "t",
        ["tonne", "tonnes", "metric ton", "metric tons", "mt"],
        MASS,
        "1000"
    ),
    e!("cwt", ["hundredweight"], MASS, "45.359237"),
    e!(
        "bu corn",
        ["bushel corn", "bushels corn"],
        MASS,
        "25.40117272"
    ),
    e!(
        "bu milo",
        ["bu sorghum", "bushel milo", "bushels milo"],
        MASS,
        "25.40117272"
    ),
    e!("bu rye", ["bushel rye", "bushels rye"], MASS, "25.40117272"),
    e!(
        "bu wheat",
        ["bushel wheat", "bushels wheat"],
        MASS,
        "27.2155422"
    ),
    e!(
        "bu soybeans",
        [
            "bu soybean",
            "bu beans",
            "bushel soybeans",
            "bushels soybeans"
        ],
        MASS,
        "27.2155422"
    ),
    e!(
        "bu barley",
        ["bushel barley", "bushels barley"],
        MASS,
        "21.77243376"
    ),
    e!(
        "bu oats",
        ["bu oat", "bushel oats", "bushels oats"],
        MASS,
        "14.51495584"
    ),
    // Length
    e!("m", ["meter", "meters", "metre", "metres"], LENGTH),
    e!("mm", ["millimeter", "millimeters"], LENGTH, "0.001"),
    e!("cm", ["centimeter", "centimeters"], LENGTH, "0.01"),
    e!("km", ["kilometer", "kilometers"], LENGTH, "1000"),
    e!("in", ["inch", "inches"], LENGTH, "0.0254"),
    e!("ft", ["foot", "feet"], LENGTH, "0.3048"),
    e!("yd", ["yard", "yards"], LENGTH, "0.9144"),
    e!("mi", ["mile", "miles"], LENGTH, "1609.344"),
    // Area
    e!("acre", ["acres", "ac"], AREA, "4046.8564224"),
    e!("ha", ["hectare", "hectares"], AREA, "10000"),
    // Volume
    e!("L", ["liter", "liters", "litre", "litres"], VOLUME, "0.001"),
    e!("mL", ["milliliter", "milliliters"], VOLUME, "0.000001"),
    e!("gal", ["gallon", "gallons"], VOLUME, "0.003785411784"),
    e!("qt", ["quart", "quarts"], VOLUME, "0.000946352946"),
    e!("pt", [], VOLUME, "0.000473176473"),
    e!("cup", ["cups"], VOLUME, "0.0002365882365"),
    e!(
        "fl oz",
        ["fluid ounce", "fluid ounces"],
        VOLUME,
        "0.0000295735295625"
    ),
    e!(
        "tbsp",
        ["tablespoon", "tablespoons"],
        VOLUME,
        "0.00001478676478125"
    ),
    e!(
        "tsp",
        ["teaspoon", "teaspoons"],
        VOLUME,
        "0.00000492892159375"
    ),
    // Time
    e!("s", ["sec", "second", "seconds"], TIME),
    e!("min", ["mins", "minute", "minutes"], TIME, "60"),
    e!("h", ["hr", "hrs", "hour", "hours"], TIME, "3600"),
    e!("day", ["days", "d"], TIME, "86400"),
    e!("wk", ["week", "weeks"], TIME, "604800"),
    e!("yr", ["yrs", "year", "years"], TIME, "31557600"),
    // Speed
    Entry {
        name: "mph",
        aliases: &[],
        dims: SPEED,
        factors: &[("1609.344", 1), ("3600", -1)],
        temp: None,
    },
    Entry {
        name: "kph",
        aliases: &[],
        dims: SPEED,
        factors: &[("1000", 1), ("3600", -1)],
        temp: None,
    },
    // Energy
    e!("J", ["joule", "joules"], ENERGY),
    e!("kJ", ["kilojoule", "kilojoules"], ENERGY, "1000"),
    e!("MJ", ["megajoule", "megajoules"], ENERGY, "1000000"),
    e!("cal", ["calorie", "calories"], ENERGY, "4.184"),
    e!("kcal", ["kilocalorie", "kilocalories"], ENERGY, "4184"),
    e!("Mcal", ["megacalorie", "megacalories"], ENERGY, "4184000"),
    e!("BTU", ["btus"], ENERGY, "1055.05585262"),
    e!("Wh", [], ENERGY, "3600"),
    e!("kWh", [], ENERGY, "3600000"),
    // Power
    e!("W", ["watt", "watts"], POWER),
    e!("kW", ["kilowatt", "kilowatts"], POWER, "1000"),
    // 550 ft·lbf/s, with lbf = 0.45359237 kg × 9.80665 m/s² exactly.
    Entry {
        name: "hp",
        aliases: &["horsepower"],
        dims: POWER,
        factors: &[("550", 1), ("0.3048", 1), ("4.4482216152605", 1)],
        temp: None,
    },
    // Pressure
    e!("Pa", ["pascal", "pascals"], PRESSURE),
    e!("kPa", [], PRESSURE, "1000"),
    e!("MPa", [], PRESSURE, "1000000"),
    e!("bar", ["bars"], PRESSURE, "100000"),
    // lbf/in², exactly.
    Entry {
        name: "psi",
        aliases: &[],
        dims: PRESSURE,
        factors: &[("4.4482216152605", 1), ("0.0254", -2)],
        temp: None,
    },
    e!("atm", [], PRESSURE, "101325"),
    e!("mmHg", [], PRESSURE, "133.322387415"),
    e!("inHg", [], PRESSURE, "3386.388640341"),
    // Ratios
    e!("%", ["percent", "pct"], RATIO, "0.01"),
    e!("ppm", [], RATIO, "0.000001"),
    e!("ppb", [], RATIO, "0.000000001"),
    // Vitamin activity
    e!("IU", [], ACTIVITY),
    e!("KIU", [], ACTIVITY, "1000"),
    e!("MIU", [], ACTIVITY, "1000000"),
    // Head count
    e!("head", ["hd"], HEAD),
    // Temperature (a size inside a compound; offset only when alone)
    Entry {
        name: "°F",
        aliases: &["f", "degf", "deg f", "fahrenheit"],
        dims: TEMPERATURE,
        factors: &[("5", 1), ("9", -1)],
        temp: Some(Temp::F),
    },
    Entry {
        name: "°C",
        aliases: &["c", "degc", "deg c", "celsius"],
        dims: TEMPERATURE,
        factors: &[],
        temp: Some(Temp::C),
    },
    Entry {
        name: "K",
        aliases: &["kelvin"],
        dims: TEMPERATURE,
        factors: &[],
        temp: Some(Temp::K),
    },
];
