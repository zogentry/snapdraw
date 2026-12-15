//! Periodic table data (all 103 elements from SnapDraw `elements.json`) and
//! WCAG-compliant CPK element coloring (`cpk-colors.ts`) with zero runtime JSON parsing.

use serde::Serialize;

/// Neutral electron mass in unified atomic mass units (u), subtracted per unit positive
/// formal charge when computing ionic monoisotopic exact masses (matching RDKit).
pub const ELECTRON_MASS: f64 = 0.000_548_579_909;

/// Static periodic table descriptor for a chemical element.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ChemicalElement {
    pub symbol: &'static str,
    pub name: &'static str,
    pub atomic_number: u8,
    pub atomic_mass: f64,
    pub valences: &'static [u8],
    pub monoisotopic_mass: f64,
}

/// Complete 103-element catalog matching `src/lib/snapdraw-core/lib/elements.json`
/// and pinned nuclide monoisotopic masses.
pub static ELEMENTS: [ChemicalElement; 103] = [
    ChemicalElement {
        symbol: "H",
        name: "Hydrogen",
        atomic_number: 1,
        atomic_mass: 1.00794,
        valences: &[1],
        monoisotopic_mass: 1.007825035,
    },
    ChemicalElement {
        symbol: "He",
        name: "Helium",
        atomic_number: 2,
        atomic_mass: 4.002602,
        valences: &[],
        monoisotopic_mass: 4.002603254,
    },
    ChemicalElement {
        symbol: "Li",
        name: "Lithium",
        atomic_number: 3,
        atomic_mass: 6.941,
        valences: &[1],
        monoisotopic_mass: 7.01600455,
    },
    ChemicalElement {
        symbol: "Be",
        name: "Beryllium",
        atomic_number: 4,
        atomic_mass: 9.012182,
        valences: &[2],
        monoisotopic_mass: 9.0121822,
    },
    ChemicalElement {
        symbol: "B",
        name: "Boron",
        atomic_number: 5,
        atomic_mass: 10.811,
        valences: &[3],
        monoisotopic_mass: 11.0093054,
    },
    ChemicalElement {
        symbol: "C",
        name: "Carbon",
        atomic_number: 6,
        atomic_mass: 12.011,
        valences: &[4],
        monoisotopic_mass: 12.0,
    },
    ChemicalElement {
        symbol: "N",
        name: "Nitrogen",
        atomic_number: 7,
        atomic_mass: 14.00674,
        valences: &[3],
        monoisotopic_mass: 14.003074002,
    },
    ChemicalElement {
        symbol: "O",
        name: "Oxygen",
        atomic_number: 8,
        atomic_mass: 15.9994,
        valences: &[2],
        monoisotopic_mass: 15.99491463,
    },
    ChemicalElement {
        symbol: "F",
        name: "Fluorine",
        atomic_number: 9,
        atomic_mass: 18.9984032,
        valences: &[1],
        monoisotopic_mass: 18.998403224,
    },
    ChemicalElement {
        symbol: "Ne",
        name: "Neon",
        atomic_number: 10,
        atomic_mass: 20.1797,
        valences: &[],
        monoisotopic_mass: 19.99244018,
    },
    ChemicalElement {
        symbol: "Na",
        name: "Sodium",
        atomic_number: 11,
        atomic_mass: 22.989768,
        valences: &[1],
        monoisotopic_mass: 22.98976928,
    },
    ChemicalElement {
        symbol: "Mg",
        name: "Magnesium",
        atomic_number: 12,
        atomic_mass: 24.305,
        valences: &[2],
        monoisotopic_mass: 23.9850417,
    },
    ChemicalElement {
        symbol: "Al",
        name: "Aluminum",
        atomic_number: 13,
        atomic_mass: 26.981539,
        valences: &[3],
        monoisotopic_mass: 26.98153863,
    },
    ChemicalElement {
        symbol: "Si",
        name: "Silicon",
        atomic_number: 14,
        atomic_mass: 28.0855,
        valences: &[4],
        monoisotopic_mass: 27.97692653,
    },
    ChemicalElement {
        symbol: "P",
        name: "Phosphorus",
        atomic_number: 15,
        atomic_mass: 30.973762,
        valences: &[3, 5],
        monoisotopic_mass: 30.97376199,
    },
    ChemicalElement {
        symbol: "S",
        name: "Sulfur",
        atomic_number: 16,
        atomic_mass: 32.066,
        valences: &[2, 4, 6],
        monoisotopic_mass: 31.97207117354,
    },
    ChemicalElement {
        symbol: "Cl",
        name: "Chlorine",
        atomic_number: 17,
        atomic_mass: 35.4527,
        valences: &[1, 3, 4, 5, 7],
        monoisotopic_mass: 34.96885268,
    },
    ChemicalElement {
        symbol: "Ar",
        name: "Argon",
        atomic_number: 18,
        atomic_mass: 39.948,
        valences: &[2],
        monoisotopic_mass: 39.96238312,
    },
    ChemicalElement {
        symbol: "K",
        name: "Potassium",
        atomic_number: 19,
        atomic_mass: 39.0983,
        valences: &[1],
        monoisotopic_mass: 38.96370668,
    },
    ChemicalElement {
        symbol: "Ca",
        name: "Calcium",
        atomic_number: 20,
        atomic_mass: 40.078,
        valences: &[2],
        monoisotopic_mass: 39.96259098,
    },
    ChemicalElement {
        symbol: "Sc",
        name: "Scandium",
        atomic_number: 21,
        atomic_mass: 44.95591,
        valences: &[3],
        monoisotopic_mass: 44.9559119,
    },
    ChemicalElement {
        symbol: "Ti",
        name: "Titanium",
        atomic_number: 22,
        atomic_mass: 47.88,
        valences: &[2, 3, 4],
        monoisotopic_mass: 47.9479463,
    },
    ChemicalElement {
        symbol: "V",
        name: "Vanadium",
        atomic_number: 23,
        atomic_mass: 50.9415,
        valences: &[2, 3, 4, 5],
        monoisotopic_mass: 50.9439595,
    },
    ChemicalElement {
        symbol: "Cr",
        name: "Chromium",
        atomic_number: 24,
        atomic_mass: 51.9961,
        valences: &[2, 3, 6],
        monoisotopic_mass: 51.9405075,
    },
    ChemicalElement {
        symbol: "Mn",
        name: "Manganese",
        atomic_number: 25,
        atomic_mass: 54.93805,
        valences: &[1, 2, 3, 4, 6, 7],
        monoisotopic_mass: 54.9380451,
    },
    ChemicalElement {
        symbol: "Fe",
        name: "Iron",
        atomic_number: 26,
        atomic_mass: 55.847,
        valences: &[2, 3, 4, 6],
        monoisotopic_mass: 55.9349375,
    },
    ChemicalElement {
        symbol: "Co",
        name: "Cobalt",
        atomic_number: 27,
        atomic_mass: 58.9332,
        valences: &[2, 3],
        monoisotopic_mass: 58.933195,
    },
    ChemicalElement {
        symbol: "Ni",
        name: "Nickel",
        atomic_number: 28,
        atomic_mass: 58.6934,
        valences: &[2, 3],
        monoisotopic_mass: 57.9353429,
    },
    ChemicalElement {
        symbol: "Cu",
        name: "Copper",
        atomic_number: 29,
        atomic_mass: 63.546,
        valences: &[1, 2],
        monoisotopic_mass: 62.9295975,
    },
    ChemicalElement {
        symbol: "Zn",
        name: "Zinc",
        atomic_number: 30,
        atomic_mass: 65.39,
        valences: &[2],
        monoisotopic_mass: 63.9291422,
    },
    ChemicalElement {
        symbol: "Ga",
        name: "Gallium",
        atomic_number: 31,
        atomic_mass: 69.723,
        valences: &[3],
        monoisotopic_mass: 68.9255736,
    },
    ChemicalElement {
        symbol: "Ge",
        name: "Germanium",
        atomic_number: 32,
        atomic_mass: 72.61,
        valences: &[2, 4],
        monoisotopic_mass: 73.9211778,
    },
    ChemicalElement {
        symbol: "As",
        name: "Arsenic",
        atomic_number: 33,
        atomic_mass: 74.92159,
        valences: &[3, 5],
        monoisotopic_mass: 74.9215965,
    },
    ChemicalElement {
        symbol: "Se",
        name: "Selenium",
        atomic_number: 34,
        atomic_mass: 78.96,
        valences: &[2, 4, 6],
        monoisotopic_mass: 79.9165213,
    },
    ChemicalElement {
        symbol: "Br",
        name: "Bromine",
        atomic_number: 35,
        atomic_mass: 79.904,
        valences: &[1, 3, 5, 7],
        monoisotopic_mass: 78.9183371,
    },
    ChemicalElement {
        symbol: "Kr",
        name: "Krypton",
        atomic_number: 36,
        atomic_mass: 83.8,
        valences: &[2],
        monoisotopic_mass: 83.911507,
    },
    ChemicalElement {
        symbol: "Rb",
        name: "Rubidium",
        atomic_number: 37,
        atomic_mass: 85.4678,
        valences: &[1],
        monoisotopic_mass: 84.91178974,
    },
    ChemicalElement {
        symbol: "Sr",
        name: "Strontium",
        atomic_number: 38,
        atomic_mass: 87.62,
        valences: &[2],
        monoisotopic_mass: 87.9056121,
    },
    ChemicalElement {
        symbol: "Y",
        name: "Yttrium",
        atomic_number: 39,
        atomic_mass: 88.90585,
        valences: &[3],
        monoisotopic_mass: 88.9058483,
    },
    ChemicalElement {
        symbol: "Zr",
        name: "Zirconium",
        atomic_number: 40,
        atomic_mass: 91.224,
        valences: &[2, 3, 4],
        monoisotopic_mass: 89.9047044,
    },
    ChemicalElement {
        symbol: "Nb",
        name: "Niobium",
        atomic_number: 41,
        atomic_mass: 92.90638,
        valences: &[2, 3, 5],
        monoisotopic_mass: 92.9063781,
    },
    ChemicalElement {
        symbol: "Mo",
        name: "Molybdenum",
        atomic_number: 42,
        atomic_mass: 95.94,
        valences: &[2, 3, 4, 5, 6],
        monoisotopic_mass: 97.9054082,
    },
    ChemicalElement {
        symbol: "Tc",
        name: "Technetium",
        atomic_number: 43,
        atomic_mass: 97.9072,
        valences: &[2, 4, 5, 6, 7],
        monoisotopic_mass: 96.906365,
    },
    ChemicalElement {
        symbol: "Ru",
        name: "Ruthenium",
        atomic_number: 44,
        atomic_mass: 101.07,
        valences: &[1, 2, 3, 4, 5, 6, 7, 8],
        monoisotopic_mass: 101.9043493,
    },
    ChemicalElement {
        symbol: "Rh",
        name: "Rhodium",
        atomic_number: 45,
        atomic_mass: 102.9055,
        valences: &[2, 3, 4, 5],
        monoisotopic_mass: 102.905504,
    },
    ChemicalElement {
        symbol: "Pd",
        name: "Palladium",
        atomic_number: 46,
        atomic_mass: 106.42,
        valences: &[2, 4],
        monoisotopic_mass: 105.903486,
    },
    ChemicalElement {
        symbol: "Ag",
        name: "Silver",
        atomic_number: 47,
        atomic_mass: 107.8682,
        valences: &[1, 2],
        monoisotopic_mass: 106.905097,
    },
    ChemicalElement {
        symbol: "Cd",
        name: "Cadmium",
        atomic_number: 48,
        atomic_mass: 112.411,
        valences: &[2],
        monoisotopic_mass: 113.9033585,
    },
    ChemicalElement {
        symbol: "In",
        name: "Indium",
        atomic_number: 49,
        atomic_mass: 114.818,
        valences: &[1, 3],
        monoisotopic_mass: 114.903878,
    },
    ChemicalElement {
        symbol: "Sn",
        name: "Tin",
        atomic_number: 50,
        atomic_mass: 118.71,
        valences: &[2, 3],
        monoisotopic_mass: 119.9021947,
    },
    ChemicalElement {
        symbol: "Sb",
        name: "Antimony",
        atomic_number: 51,
        atomic_mass: 121.757,
        valences: &[3, 5],
        monoisotopic_mass: 120.9038157,
    },
    ChemicalElement {
        symbol: "Te",
        name: "Tellurium",
        atomic_number: 52,
        atomic_mass: 127.6,
        valences: &[2, 4, 6],
        monoisotopic_mass: 129.9062244,
    },
    ChemicalElement {
        symbol: "I",
        name: "Iodine",
        atomic_number: 53,
        atomic_mass: 126.90447,
        valences: &[1, 3, 5, 7],
        monoisotopic_mass: 126.904473,
    },
    ChemicalElement {
        symbol: "Xe",
        name: "Xenon",
        atomic_number: 54,
        atomic_mass: 131.29,
        valences: &[2, 4, 6],
        monoisotopic_mass: 131.9041535,
    },
    ChemicalElement {
        symbol: "Cs",
        name: "Cesium",
        atomic_number: 55,
        atomic_mass: 132.90543,
        valences: &[1],
        monoisotopic_mass: 132.9054519,
    },
    ChemicalElement {
        symbol: "Ba",
        name: "Barium",
        atomic_number: 56,
        atomic_mass: 137.327,
        valences: &[2],
        monoisotopic_mass: 137.9052472,
    },
    ChemicalElement {
        symbol: "La",
        name: "Lanthanum",
        atomic_number: 57,
        atomic_mass: 138.9055,
        valences: &[3],
        monoisotopic_mass: 138.9063533,
    },
    ChemicalElement {
        symbol: "Ce",
        name: "Cerium",
        atomic_number: 58,
        atomic_mass: 140.115,
        valences: &[3, 4],
        monoisotopic_mass: 139.9054387,
    },
    ChemicalElement {
        symbol: "Pr",
        name: "Praseodymium",
        atomic_number: 59,
        atomic_mass: 140.90765,
        valences: &[3, 4],
        monoisotopic_mass: 140.9076528,
    },
    ChemicalElement {
        symbol: "Nd",
        name: "Neodymium",
        atomic_number: 60,
        atomic_mass: 144.24,
        valences: &[3],
        monoisotopic_mass: 141.9077233,
    },
    ChemicalElement {
        symbol: "Pm",
        name: "Promethium",
        atomic_number: 61,
        atomic_mass: 144.9127,
        valences: &[3],
        monoisotopic_mass: 144.912749,
    },
    ChemicalElement {
        symbol: "Sm",
        name: "Samarium",
        atomic_number: 62,
        atomic_mass: 150.36,
        valences: &[2, 3],
        monoisotopic_mass: 151.9197324,
    },
    ChemicalElement {
        symbol: "Eu",
        name: "Europium",
        atomic_number: 63,
        atomic_mass: 151.965,
        valences: &[2, 3],
        monoisotopic_mass: 152.9212303,
    },
    ChemicalElement {
        symbol: "Gd",
        name: "Gadolinium",
        atomic_number: 64,
        atomic_mass: 157.25,
        valences: &[3],
        monoisotopic_mass: 157.9241039,
    },
    ChemicalElement {
        symbol: "Tb",
        name: "Terbium",
        atomic_number: 65,
        atomic_mass: 158.92534,
        valences: &[3, 4],
        monoisotopic_mass: 158.9253468,
    },
    ChemicalElement {
        symbol: "Dy",
        name: "Dysprosium",
        atomic_number: 66,
        atomic_mass: 162.5,
        valences: &[3],
        monoisotopic_mass: 163.9291748,
    },
    ChemicalElement {
        symbol: "Ho",
        name: "Holmium",
        atomic_number: 67,
        atomic_mass: 164.93032,
        valences: &[3],
        monoisotopic_mass: 164.9303221,
    },
    ChemicalElement {
        symbol: "Er",
        name: "Erbium",
        atomic_number: 68,
        atomic_mass: 167.26,
        valences: &[3],
        monoisotopic_mass: 165.9302931,
    },
    ChemicalElement {
        symbol: "Tm",
        name: "Thulium",
        atomic_number: 69,
        atomic_mass: 168.93421,
        valences: &[3],
        monoisotopic_mass: 168.9342133,
    },
    ChemicalElement {
        symbol: "Yb",
        name: "Ytterbium",
        atomic_number: 70,
        atomic_mass: 173.04,
        valences: &[2, 3],
        monoisotopic_mass: 173.9388621,
    },
    ChemicalElement {
        symbol: "Lu",
        name: "Lutetium",
        atomic_number: 71,
        atomic_mass: 174.967,
        valences: &[3],
        monoisotopic_mass: 174.9407718,
    },
    ChemicalElement {
        symbol: "Hf",
        name: "Hafnium",
        atomic_number: 72,
        atomic_mass: 178.49,
        valences: &[4],
        monoisotopic_mass: 179.94655,
    },
    ChemicalElement {
        symbol: "Ta",
        name: "Tantalum",
        atomic_number: 73,
        atomic_mass: 180.9479,
        valences: &[3, 5],
        monoisotopic_mass: 180.9479958,
    },
    ChemicalElement {
        symbol: "W",
        name: "Tungsten",
        atomic_number: 74,
        atomic_mass: 183.84,
        valences: &[2, 3, 4, 5, 6],
        monoisotopic_mass: 183.9509312,
    },
    ChemicalElement {
        symbol: "Re",
        name: "Rhenium",
        atomic_number: 75,
        atomic_mass: 186.207,
        valences: &[1, 2, 3, 4, 5, 6, 7],
        monoisotopic_mass: 186.9557531,
    },
    ChemicalElement {
        symbol: "Os",
        name: "Osmium",
        atomic_number: 76,
        atomic_mass: 190.23,
        valences: &[3, 4, 6, 8],
        monoisotopic_mass: 191.9614807,
    },
    ChemicalElement {
        symbol: "Ir",
        name: "Iridium",
        atomic_number: 77,
        atomic_mass: 192.22,
        valences: &[2, 3, 4, 5, 6, 7, 8],
        monoisotopic_mass: 192.9629264,
    },
    ChemicalElement {
        symbol: "Pt",
        name: "Platinum",
        atomic_number: 78,
        atomic_mass: 195.08,
        valences: &[2, 4],
        monoisotopic_mass: 194.9647911,
    },
    ChemicalElement {
        symbol: "Au",
        name: "Gold",
        atomic_number: 79,
        atomic_mass: 196.96654,
        valences: &[1, 3],
        monoisotopic_mass: 196.9665687,
    },
    ChemicalElement {
        symbol: "Hg",
        name: "Mercury",
        atomic_number: 80,
        atomic_mass: 200.59,
        valences: &[2],
        monoisotopic_mass: 201.970643,
    },
    ChemicalElement {
        symbol: "Tl",
        name: "Thallium",
        atomic_number: 81,
        atomic_mass: 204.3833,
        valences: &[1, 3],
        monoisotopic_mass: 204.9744275,
    },
    ChemicalElement {
        symbol: "Pb",
        name: "Lead",
        atomic_number: 82,
        atomic_mass: 207.2,
        valences: &[2, 4],
        monoisotopic_mass: 207.9766521,
    },
    ChemicalElement {
        symbol: "Bi",
        name: "Bismuth",
        atomic_number: 83,
        atomic_mass: 208.98037,
        valences: &[3, 5],
        monoisotopic_mass: 208.9803987,
    },
    ChemicalElement {
        symbol: "Po",
        name: "Polonium",
        atomic_number: 84,
        atomic_mass: 208.9824,
        valences: &[2, 4, 6],
        monoisotopic_mass: 208.9824304,
    },
    ChemicalElement {
        symbol: "At",
        name: "Astatine",
        atomic_number: 85,
        atomic_mass: 209.9871,
        valences: &[1, 3, 5, 7],
        monoisotopic_mass: 209.987148,
    },
    ChemicalElement {
        symbol: "Rn",
        name: "Radon",
        atomic_number: 86,
        atomic_mass: 222.0176,
        valences: &[2, 4, 6],
        monoisotopic_mass: 222.0175706,
    },
    ChemicalElement {
        symbol: "Fr",
        name: "Francium",
        atomic_number: 87,
        atomic_mass: 223.0197,
        valences: &[1],
        monoisotopic_mass: 223.0197359,
    },
    ChemicalElement {
        symbol: "Ra",
        name: "Radium",
        atomic_number: 88,
        atomic_mass: 226.0254,
        valences: &[2],
        monoisotopic_mass: 226.0254026,
    },
    ChemicalElement {
        symbol: "Ac",
        name: "Actinium",
        atomic_number: 89,
        atomic_mass: 227.0278,
        valences: &[3],
        monoisotopic_mass: 227.0277521,
    },
    ChemicalElement {
        symbol: "Th",
        name: "Thorium",
        atomic_number: 90,
        atomic_mass: 232.0381,
        valences: &[4],
        monoisotopic_mass: 232.0380553,
    },
    ChemicalElement {
        symbol: "Pa",
        name: "Protactinium",
        atomic_number: 91,
        atomic_mass: 231.03588,
        valences: &[4, 5],
        monoisotopic_mass: 231.035884,
    },
    ChemicalElement {
        symbol: "U",
        name: "Uranium",
        atomic_number: 92,
        atomic_mass: 238.0289,
        valences: &[2, 3, 4, 5, 6],
        monoisotopic_mass: 238.0507882,
    },
    ChemicalElement {
        symbol: "Np",
        name: "Neptunium",
        atomic_number: 93,
        atomic_mass: 237.0482,
        valences: &[3, 4, 5, 6],
        monoisotopic_mass: 236.04657,
    },
    ChemicalElement {
        symbol: "Pu",
        name: "Plutonium",
        atomic_number: 94,
        atomic_mass: 244.0642,
        valences: &[3, 4, 5, 6],
        monoisotopic_mass: 238.0495599,
    },
    ChemicalElement {
        symbol: "Am",
        name: "Americium",
        atomic_number: 95,
        atomic_mass: 243.0614,
        valences: &[2, 3, 4, 5, 6],
        monoisotopic_mass: 241.0568291,
    },
    ChemicalElement {
        symbol: "Cm",
        name: "Curium",
        atomic_number: 96,
        atomic_mass: 247.0703,
        valences: &[3, 4],
        monoisotopic_mass: 243.0613891,
    },
    ChemicalElement {
        symbol: "Bk",
        name: "Berkelium",
        atomic_number: 97,
        atomic_mass: 247.0703,
        valences: &[3, 4],
        monoisotopic_mass: 247.070307,
    },
    ChemicalElement {
        symbol: "Cf",
        name: "Californium",
        atomic_number: 98,
        atomic_mass: 251.0796,
        valences: &[3],
        monoisotopic_mass: 249.0748535,
    },
    ChemicalElement {
        symbol: "Es",
        name: "Einsteinium",
        atomic_number: 99,
        atomic_mass: 252.0829,
        valences: &[3],
        monoisotopic_mass: 252.08298,
    },
    ChemicalElement {
        symbol: "Fm",
        name: "Fermium",
        atomic_number: 100,
        atomic_mass: 257.0951,
        valences: &[3],
        monoisotopic_mass: 257.095105,
    },
    ChemicalElement {
        symbol: "Md",
        name: "Mendelevium",
        atomic_number: 101,
        atomic_mass: 258.0984,
        valences: &[3],
        monoisotopic_mass: 258.098431,
    },
    ChemicalElement {
        symbol: "No",
        name: "Nobelium",
        atomic_number: 102,
        atomic_mass: 259.101,
        valences: &[3],
        monoisotopic_mass: 259.10103,
    },
    ChemicalElement {
        symbol: "Lr",
        name: "Lawrencium",
        atomic_number: 103,
        atomic_mass: 262.1098,
        valences: &[3],
        monoisotopic_mass: 262.10963,
    },
];

/// Return the full 103-element slice in ascending atomic-number order.
#[must_use]
pub fn all_elements() -> &'static [ChemicalElement] {
    &ELEMENTS
}

/// Look up an element by exact symbol (`"C"`, `"Cl"`, `"Si"`, etc.).
#[must_use]
pub fn element_by_symbol(symbol: &str) -> Option<&'static ChemicalElement> {
    ELEMENTS.iter().find(|el| el.symbol == symbol)
}

/// Look up an element by atomic number (`1..=103`).
#[must_use]
pub fn element_by_atomic_number(atomic_number: u8) -> Option<&'static ChemicalElement> {
    atomic_number
        .checked_sub(1)
        .and_then(|idx| ELEMENTS.get(usize::from(idx)))
}

/// Returns `true` if `symbol` is one of the 103 recognized periodic table symbols.
#[must_use]
pub fn is_element_symbol(symbol: &str) -> bool {
    element_by_symbol(symbol).is_some()
}

/// Compute effective maximum covalent bond order sum for an element symbol and formal charge.
/// Returns `None` for unknown symbols or elements with no listed valences (`valences.is_empty()`).
#[must_use]
pub fn effective_max_valence(symbol: &str, charge: i32) -> Option<i32> {
    let el = element_by_symbol(symbol)?;
    let max_v = i32::from(el.valences.iter().copied().max()?);
    let z = el.atomic_number;
    if z == 1 {
        Some(1_i32.saturating_sub(charge.saturating_abs()))
    } else if matches!(z, 5 | 13 | 31 | 49) {
        Some(max_v.saturating_sub(charge))
    } else if matches!(z, 6 | 14 | 32) {
        Some(max_v.saturating_sub(charge.saturating_abs()))
    } else {
        Some(max_v.saturating_add(charge))
    }
}

/// Return the nuclide mass (u) for an element symbol and integer mass number `mass_number`,
/// falling back to the element's monoisotopic mass shifted by the mass-number offset.
#[must_use]
pub fn nuclide_mass(symbol: &str, mass_number: u32) -> f64 {
    match (symbol, mass_number) {
        ("H", 1) => 1.007_825_035,
        ("H", 2) => 2.014_101_779,
        ("H", 3) => 3.016_049_268,
        ("C", 12) => 12.0,
        ("C", 13) => 13.003_354_826,
        ("C", 14) => 14.003_241_989,
        ("N", 14) => 14.003_074_002,
        ("N", 15) => 15.000_108_965,
        ("O", 16) => 15.994_914_63,
        ("O", 17) => 16.999_131_22,
        ("O", 18) => 17.999_160_3,
        ("F", 18) => 18.000_938_0,
        ("F", 19) => 18.998_403_224,
        ("Si", 28) => 27.976_926_53,
        ("Si", 29) => 28.976_494_7,
        ("Si", 30) => 29.973_770_2,
        ("P", 31) => 30.973_761_99,
        ("P", 32) => 31.973_907_27,
        ("S", 32) => 31.972_071_173_54,
        ("S", 33) => 32.971_458_908_62,
        ("S", 34) => 33.967_867_011,
        ("S", 36) => 35.967_080_692,
        ("Cl", 35) => 34.968_852_68,
        ("Cl", 37) => 36.965_902_6,
        ("Br", 79) => 78.918_337_1,
        ("Br", 81) => 80.916_289_7,
        ("I", 125) => 124.904_630,
        ("I", 127) => 126.904_471_9,
        ("I", 131) => 130.906_125,
        _ => element_by_symbol(symbol).map_or_else(
            || f64::from(mass_number),
            |el| {
                let base_iso = el.monoisotopic_mass.round();
                if (f64::from(mass_number) - base_iso).abs() < 0.1 {
                    el.monoisotopic_mass
                } else {
                    el.monoisotopic_mass + (f64::from(mass_number) - base_iso)
                }
            },
        ),
    }
}

/// Compute implicit hydrogen count for an atom matching SnapDraw 0.33.1 / RDKit parity.
#[must_use]
pub fn implicit_hydrogens(symbol: &str, bond_order_sum: i32, charge: i32) -> u32 {
    let Some(el) = element_by_symbol(symbol) else {
        return 0;
    };
    let z = el.atomic_number;
    if (matches!(z, 5 | 13 | 31 | 49) && charge == -1) || (matches!(z, 7 | 15 | 33) && charge == 1)
    {
        return (4 - bond_order_sum).max(0) as u32;
    }
    if z == 8 && charge == 1 {
        return (3 - bond_order_sum).max(0) as u32;
    }
    if matches!(z, 16 | 34 | 52) && charge == 1 && bond_order_sum <= 3 {
        return (3 - bond_order_sum).max(0) as u32;
    }
    let needed = bond_order_sum.saturating_add(charge.saturating_abs());
    for &v in el.valences {
        let val = i32::from(v);
        if val >= needed {
            return (val - needed).max(0) as u32;
        }
    }
    0
}

/// Return the WCAG AA (>= 4.5:1) CPK hex color for an element symbol in dark or light mode.
/// Verified against Light (`#FFFFFF`), Dark (`#292929`), Mocha (`#1e1e2e`), and Nord (`#3b4252`).
#[must_use]
pub fn cpk_color(symbol: &str, dark_mode: bool) -> &'static str {
    let bytes = symbol.as_bytes();
    let normalized: [u8; 2] = match bytes.len() {
        1 if bytes[0].is_ascii_alphabetic() => [bytes[0].to_ascii_uppercase(), 0],
        2 if bytes[0].is_ascii_alphabetic() && bytes[1].is_ascii_alphabetic() => {
            [bytes[0].to_ascii_uppercase(), bytes[1].to_ascii_lowercase()]
        }
        _ => return if dark_mode { "#B4B4BC" } else { "#52525B" },
    };

    if dark_mode {
        match &normalized {
            b"H\0" => "#FFFFFF",
            b"C\0" => "#D4D4D8",
            b"N\0" => "#82AEFF",
            b"O\0" => "#FF8E8E",
            b"S\0" => "#FACC15",
            b"P\0" => "#FFA94D",
            b"F\0" => "#6EE7B7",
            b"Cl" => "#4ADE80",
            b"Br" => "#F59E0B",
            b"I\0" => "#D8B4FE",
            b"Li" => "#E9D5FF",
            b"Na" => "#C4B5FD",
            b"K\0" => "#A5B4FC",
            b"Mg" => "#86EFAC",
            b"Ca" => "#CBD5E1",
            b"Fe" => "#FDBA74",
            b"Zn" => "#CBD5E1",
            b"B\0" => "#F9A8D4",
            b"Si" => "#B5B0AC",
            b"As" => "#E9D5FF",
            b"He" => "#E0F2FE",
            b"Ne" => "#BAE6FD",
            b"Ar" => "#7DD3FC",
            _ => "#B4B4BC",
        }
    } else {
        match &normalized {
            b"H\0" => "#1A1918",
            b"C\0" => "#404040",
            b"N\0" => "#1D4ED8",
            b"O\0" => "#DC2626",
            b"S\0" => "#9A6700",
            b"P\0" => "#C2410C",
            b"F\0" => "#047857",
            b"Cl" => "#15803D",
            b"Br" => "#9A3412",
            b"I\0" => "#6B21A8",
            b"Li" => "#7E22CE",
            b"Na" => "#6D28D9",
            b"K\0" => "#5B21B6",
            b"Mg" => "#15803D",
            b"Ca" => "#475569",
            b"Fe" => "#B45309",
            b"Zn" => "#52525B",
            b"B\0" => "#BE185D",
            b"Si" => "#57534E",
            b"As" => "#7E22CE",
            b"He" => "#0369A1",
            b"Ne" => "#0369A1",
            b"Ar" => "#075985",
            _ => "#52525B",
        }
    }
}

/// Returns `true` if a molecule contains heteroatoms beyond `C` and `H`.
#[must_use]
pub fn should_use_cpk<'a>(elements: impl IntoIterator<Item = &'a str>) -> bool {
    elements
        .into_iter()
        .any(|el| matches!(el, "N" | "O" | "S" | "P" | "F" | "Cl" | "Br" | "I"))
}

/// Whether a standalone (0-neighbor) hydride of `element` is conventionally written
/// H-first (`H2O`, `H2S`, `HF`, `HCl`, `HBr`, `HI`, `H2Se`, `H2Te`).
#[must_use]
pub fn is_h_first_standalone_element(element: &str) -> bool {
    matches!(element, "O" | "S" | "Se" | "Te" | "F" | "Cl" | "Br" | "I")
}
