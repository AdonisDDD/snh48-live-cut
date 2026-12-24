//! PCM blocks are on the ASR clock (mono signed 16-bit LE at 16 kHz).
//! Each half-second stores RMS, peak, quiet subframes and a periodicity hint.
pub const BLOCK: usize = 8000;
pub const FORMAT: &str = "pcm16-v1";
pub type Bin = (i16, i16, u8, u16);
#[derive(Default)]
pub struct Meter {
    buf: Vec<i16>,
    bins: Vec<Bin>,
    samples: u64,
}
fn db(x: f64) -> i16 {
    (20. * (x.max(1.) / 32768.).log10()).round() as i16
}
// Normalized correlation of a decimated, locally centered loud subframe.
// Suppress weak/nonperiodic estimates. Octave errors are possible.
fn pitch(x: &[i16]) -> u16 {
    if x.len() < 640 {
        return 0;
    }
    let mut y = [0f32; 160];
    for (v, c) in y.iter_mut().zip(x.as_chunks::<4>().0) {
        *v = c.iter().map(|&s| f32::from(s)).sum::<f32>() / 4.;
    }
    let mean = y.iter().sum::<f32>() / 160.;
    for v in &mut y {
        *v -= mean;
    }
    let mut best = 0.67;
    let mut hz = 0;
    for lag in 8..=50 {
        let (mut xy, mut xx, mut yy) = (0., 0., 0.);
        for i in lag..y.len() {
            let (a, b) = (y[i], y[i - lag]);
            xy += a * b;
            xx += a * a;
            yy += b * b;
        }
        let score = xy / (xx * yy).max(1.).sqrt();
        if score > best {
            hz = 4000 / lag as u16;
            best = score + 0.015;
        }
    }
    hz
}
impl Meter {
    // Only whole, aligned blocks belong to this PCM digest. Recompute both
    // edges so a changed neighbour can never lend a cross-boundary bin.
    pub fn feed(&mut self, pcm: &[u8], cached: Option<&[Bin]>) -> &[Bin] {
        let prefix = if self.buf.is_empty() {
            0
        } else {
            (BLOCK - self.buf.len()) * 2
        }
        .min(pcm.len());
        self.consume(&pcm[..prefix]);
        let begin = self.bins.len();
        let n = (pcm.len() - prefix) / (2 * BLOCK);
        let stop = prefix + n * 2 * BLOCK;
        if let Some(rows) = cached.filter(|r| r.len() == n) {
            self.bins.extend_from_slice(rows);
            self.samples += (n * BLOCK) as u64;
        } else {
            self.consume(&pcm[prefix..stop]);
        }
        self.consume(&pcm[stop..]);
        &self.bins[begin..]
    }
    fn consume(&mut self, pcm: &[u8]) {
        for b in pcm.as_chunks::<2>().0 {
            self.buf.push(i16::from_le_bytes([b[0], b[1]]));
            self.samples += 1;
            if self.buf.len() == BLOCK {
                self.flush()
            }
        }
    }
    fn flush(&mut self) {
        if self.buf.is_empty() {
            return;
        }
        let mut total = 0.;
        let mut peak = 0.;
        let mut loud = 0.;
        let mut segment = &[][..];
        let mut quiet = 0;
        for x in self.buf.chunks(640) {
            let mut power = 0.;
            for &v in x {
                let v = f64::from(v);
                peak = f64::max(peak, v.abs());
                power += v * v;
            }
            total += power;
            let rms = (power / x.len() as f64).sqrt();
            if db(rms) < -52 {
                quiet += 1
            }
            if rms > loud && x.len() == 640 {
                loud = rms;
                segment = x;
            }
        }
        self.bins.push((
            db((total / self.buf.len() as f64).sqrt()),
            db(peak),
            quiet,
            if db(loud) > -52 { pitch(segment) } else { 0 },
        ));
        self.buf.clear();
    }
    pub fn finish(mut self) -> (u64, Vec<Bin>) {
        self.flush();
        (self.samples, self.bins)
    }
}
