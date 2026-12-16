/// Separable true Gaussian over an A8 plane, the reference a toolkit without a blur API has to write itself.
pub fn gaussian(alpha: &mut [u8], width: usize, height: usize, sigma: f32) {
    let radius = (sigma * 3.0).ceil() as isize;
    let mut kernel: Vec<f32> = (-radius..=radius)
        .map(|i| (-((i * i) as f32) / (2.0 * sigma * sigma)).exp())
        .collect();
    let sum: f32 = kernel.iter().sum();
    kernel.iter_mut().for_each(|k| *k /= sum);
    let mut horizontal = vec![0f32; width * height];
    for y in 0..height {
        for x in 0..width {
            let mut acc = 0.0;
            for (i, k) in kernel.iter().enumerate() {
                let sx = x as isize + i as isize - radius;
                if (0..width as isize).contains(&sx) {
                    acc += f32::from(alpha[y * width + sx as usize]) * k;
                }
            }
            horizontal[y * width + x] = acc;
        }
    }
    for y in 0..height {
        for x in 0..width {
            let mut acc = 0.0;
            for (i, k) in kernel.iter().enumerate() {
                let sy = y as isize + i as isize - radius;
                if (0..height as isize).contains(&sy) {
                    acc += horizontal[sy as usize * width + x] * k;
                }
            }
            alpha[y * width + x] = (acc + 0.5) as u8;
        }
    }
}
