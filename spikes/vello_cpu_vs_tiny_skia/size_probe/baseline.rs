fn main() {
    let mut frame = vec![255u8; 64 * 64 * 4];
    frame[0] = std::env::args().count() as u8;
    println!("{}", frame.iter().map(|b| u64::from(*b)).sum::<u64>());
}
