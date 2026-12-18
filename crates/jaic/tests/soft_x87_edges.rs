//! The interpreter's software x87 `long double` gives the x87 unit's bits on edge encodings: NaN
//! selection and payloads, the default NaN of an invalid operation, unsupported encodings,
//! denormals, pseudo-denormals, infinities, and the extremes. The table is the hardware's output,
//! made by `examples/x87_edges_generate.rs`.
//!
//! Ours: the x87 edge-case table for the soft long double
use jaic::wide_float::{Arith, WideFloat, arith};

const TABLE: &str = include_str!("fixtures/x87-edges.txt");

type Bytes = [u8; 16];

fn parse(word: &str) -> Bytes {
    let (exponent, significand) = word.split_once(':').unwrap();
    let exponent = u128::from_str_radix(exponent, 16).unwrap();
    let significand = u128::from_str_radix(significand, 16).unwrap();

    (exponent << 64 | significand).to_le_bytes()
}

fn show(bytes: &Bytes) -> String {
    let bits = u128::from_le_bytes(*bytes);

    format!("{:04x}:{:016x}", bits >> 64 & 0xffff, bits as u64)
}

#[test]
fn soft_x87_matches_the_hardware_table() {
    let operands: Vec<Bytes> = TABLE
        .lines()
        .filter_map(|line| line.strip_prefix("operand "))
        .map(parse)
        .collect();
    let mut checked = 0;
    let mut wrong = Vec::new();

    for line in TABLE.lines().filter(|l| !l.starts_with('#')) {
        let mut words = line.split(' ');
        let op = match words.next().unwrap() {
            "add" => Arith::Add,
            "mul" => Arith::Mul,
            "div" => Arith::Div,
            _ => continue,
        };
        let a = operands[words.next().unwrap().parse::<usize>().unwrap()];

        for (b, want) in operands.iter().zip(words) {
            let got = show(&arith(WideFloat::X87, op, &a, b));

            checked += 1;

            if got != want {
                wrong.push(format!(
                    "{op:?} {} {}: {got}, hardware {want}",
                    show(&a),
                    show(b)
                ));
            }
        }
    }

    assert_eq!(checked, 3 * operands.len() * operands.len());
    assert!(
        wrong.is_empty(),
        "{} of {checked} differ:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(40)].join("\n")
    );
}
