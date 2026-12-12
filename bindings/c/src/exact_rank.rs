//! Rank checks for cases where cancellation leaves a spurious nonzero LU pivot.
//! Only an exact dependency invalidates a successful numerical result.

use nalgebra::DMatrix;
use num_bigint::BigInt;

// Write a finite double exactly as a signed integer times a power of two.
fn parts(x: f64) -> (i64, i32) {
    let bits = x.abs().to_bits();
    let exponent = (bits >> 52) as i32;
    let mut mantissa = (bits & ((1 << 52) - 1)) as i64;
    if exponent != 0 {
        mantissa |= 1 << 52;
    }
    if x < 0.0 {
        mantissa = -mantissa;
    }
    (mantissa, exponent.max(1) - 1075)
}

pub(super) fn scale(values: impl Iterator<Item = f64>) -> usize {
    values
        .filter(|&x| x != 0.0)
        .map(|x| (-parts(x).1).max(0) as usize)
        .max()
        .unwrap_or_default()
}

pub(super) fn scaled(x: f64, shift: usize) -> BigInt {
    if x == 0.0 {
        return BigInt::ZERO;
    }
    let (mantissa, exponent) = parts(x);
    BigInt::from(mantissa) << (shift as i32 + exponent) as usize
}

// A nonzero determinant modulo an odd prime proves full rank over the
// rationals. A zero residue proves nothing and requires the integer check.
// With p = 2^16 + 1, 2^32 = 1 mod p, including for negative input powers.
// Each product is at most 2^32. A square f64 slice fits fewer than 2^31
// rows, so an entire dot product fits u64 before reduction.
pub(super) fn invertible_innovation(p: &DMatrix<f64>, h: &DMatrix<f64>, r: &[f64]) -> bool {
    const PRIME: u64 = 65537;
    fn residue(x: f64) -> u64 {
        let (mantissa, exponent) = parts(x);
        let m = mantissa.rem_euclid(PRIME as i64) as u64;
        (m << exponent.rem_euclid(32)) % PRIME
    }
    let h = h.map(residue);
    let ph = (p.map(residue) * &h).map(|x| x % PRIME);
    let mut a = h.tr_mul(&ph);
    for (x, &noise) in a.iter_mut().zip(r) {
        *x = (*x + residue(noise)) % PRIME;
    }
    for k in 0..a.ncols() {
        let Some(pivot) = (k..a.nrows()).find(|&i| a[(i, k)] != 0) else {
            return false;
        };
        a.swap_rows(k, pivot);
        for j in k + 1..a.ncols() {
            for i in k + 1..a.nrows() {
                a[(i, j)] = (a[(i, j)] * a[(k, k)] + (PRIME - a[(i, k)]) * a[(k, j)]) % PRIME;
            }
        }
    }
    true
}

// Fraction-free Gaussian elimination (Bareiss). Each division is exact,
// including after a row exchange. No magnitude threshold applies to a pivot.
pub(super) fn full_column_rank(mut a: DMatrix<BigInt>) -> bool {
    let mut divisor = BigInt::from(1);
    for k in 0..a.ncols() {
        let Some(pivot) = (k..a.nrows()).find(|&i| a[(i, k)] != BigInt::ZERO) else {
            return false;
        };
        a.swap_rows(k, pivot);
        for j in k + 1..a.ncols() {
            for i in k + 1..a.nrows() {
                a[(i, j)] = (&a[(i, j)] * &a[(k, k)] - &a[(i, k)] * &a[(k, j)]) / &divisor;
            }
        }
        divisor = a[(k, k)].clone();
    }
    true
}
