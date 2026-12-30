//! cargo run --release --example wav -- MODEL_DIR ru,en,de file.wav [fast]
use voice_auto::{audio::Resampler, engine::Engine};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().collect();
    let langs: Vec<String> = a[2].split(',').map(String::from).collect();
    let mut wav = hound::WavReader::open(&a[3])?;
    let rate = wav.spec().sample_rate;
    let x: Vec<f32> = wav.samples::<i16>().map(|v| v.unwrap() as f32 / 32768.0).collect();
    let mut engine = Engine::default();
    let t = std::time::Instant::now();
    engine.load(a[1].as_ref(), &langs)?;
    eprintln!("load {:?}", t.elapsed());
    let t = std::time::Instant::now();
    let mut tr = engine.start(&langs, a.len() > 4, Default::default());
    let mut resampler = Resampler::new(rate);
    let (mut fed, mut first) = (0.0, None);
    let ms: usize = std::env::var("MS").map_or(50, |v| v.parse().unwrap());
    for c in x.chunks(rate as usize * ms / 1000) {
        if std::env::var("RT").is_ok() { std::thread::sleep(std::time::Duration::from_millis(ms as u64)); }
        tr.push(&resampler.push(c));
        fed += c.len() as f32 / rate as f32;
        if first.is_none() && !(tr.text().is_empty() && tr.preview().is_empty()) {
            first = Some(fed);
        }
    }
    println!("{}", tr.finish());
    eprintln!("decode {:.2}s for {fed:.1}s audio; first words at {:?}s of audio", t.elapsed().as_secs_f32(), first);
    Ok(())
}
