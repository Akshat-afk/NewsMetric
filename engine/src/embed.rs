//! The language model: turns a headline into 384 numbers that stand for its meaning. all-MiniLM-L6-v2, run by ONNX Runtime.

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use ort::environment::Environment;
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;
use ort::value::Tensor;
use tokenizers::{EncodeOptions, Tokenizer, TruncationParams};

use crate::maths::{DIM, unit};

pub type Failure = Box<dyn std::error::Error + Send + Sync>;
const MAX_TOKENS: usize = 256;
const BATCH: usize = 8;
/// (workers, threads of each). Each worker holds its own copy of the model. Two workers of two threads are nearly as fast as four
/// of one, and need 180 MB less.
pub const COMPUTER: (usize, usize) = (2, 2);
/// One copy of the model, on the four fast cores that most phones have.
pub const PHONE: (usize, usize) = (1, 4);
/// Android can report a processor feature (SME2) that then stops the app when it is used, as the emulator does on a Mac with an M4.
/// Without the routines that use it, the newest phones are about 14% slower here.
const SKIP_NEWEST_ROUTINES: &str = if cfg!(target_os = "android") { "1" } else { "0" };

/// ONNX Runtime can be started only once. An app refreshes many times, so it stays after the first.
pub fn environment() -> Result<&'static Environment, Failure> {
    static STARTED: OnceLock<Environment> = OnceLock::new();
    static STARTING: Mutex<()> = Mutex::new(());
    let _one = STARTING.lock().unwrap_or_else(|e| e.into_inner());
    if STARTED.get().is_none() {
        STARTED.set(ort::init().with_name("newsmetric").build()?).ok();
    }
    STARTED.get().ok_or_else(|| "ONNX Runtime did not start".into())
}

/// Opens the model when the first text comes. It takes much memory, so close it when the texts are done.
pub struct Meaning {
    open: Box<dyn Fn() -> Result<Embedder, Failure> + Send>,
    model: Option<Embedder>,
}

impl Meaning {
    pub fn new(open: impl Fn() -> Result<Embedder, Failure> + Send + 'static) -> Meaning {
        Meaning { open: Box::new(open), model: None }
    }

    /// The model this device uses. On a computer it is downloaded the first time.
    pub fn usual() -> Meaning {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        return Meaning::new(Embedder::built_in);
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        Meaning::new(|| Embedder::open(&crate::models::folder(&crate::models::MEANING)?, COMPUTER))
    }

    pub fn embed(&mut self, texts: &[String]) -> Result<Vec<Vec<f32>>, Failure> {
        if texts.is_empty() {
            return Ok(vec![]);
        }
        if self.model.is_none() {
            self.model = Some((self.open)()?);
        }
        self.model.as_mut().unwrap().embed(texts)
    }

    pub fn close(&mut self) {
        self.model = None;
    }
}

pub struct Embedder {
    tokenizer: Tokenizer,
    sessions: Vec<Session>,
}

impl Embedder {
    /// For computers: `folder` holds model.onnx and tokenizer.json.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn open(folder: &Path, workers: (usize, usize)) -> Result<Embedder, Failure> {
        Embedder::new(environment()?, &std::fs::read(folder.join("model.onnx"))?, &std::fs::read(folder.join("tokenizer.json"))?, workers)
    }

    /// For phones: a smaller model is part of the app. engine/phone.sh puts the model in place.
    #[cfg(any(target_os = "android", target_os = "ios"))]
    pub fn built_in() -> Result<Embedder, Failure> {
        Embedder::new(environment()?, include_bytes!("../phone/model.onnx"), include_bytes!("../phone/tokenizer.json"), PHONE)
    }

    /// Each worker reads its own headlines, which is faster than sharing the work on each one.
    fn new(environment: &Environment, model: &[u8], tokenizer: &[u8], (workers, threads): (usize, usize)) -> Result<Embedder, Failure> {
        let sessions = (0..workers.max(1)).map(|_| -> ort::Result<Session> {
            Ok(Session::builder(environment)?.with_optimization_level(GraphOptimizationLevel::Level3)?.with_intra_threads(threads)?
                .with_config_entry("mlas.disable_kleidiai", SKIP_NEWEST_ROUTINES)?
                .commit_from_memory(model)?)
        }).collect::<Result<_, _>>()?;
        Ok(Embedder { tokenizer: tokenizers::from_bytes(tokenizer)?, sessions })
    }

    /// One vector of length 1 per text.
    pub fn embed(&mut self, texts: &[String]) -> Result<Vec<Vec<f32>>, Failure> {
        if texts.is_empty() {
            return Ok(vec![]);
        }
        let options = EncodeOptions::default().without_padding().with_truncation(TruncationParams::new(MAX_TOKENS));
        let encoded = self.tokenizer.encode(texts.to_vec(), &options).wait()?;
        let tokens: Vec<Vec<i64>> = encoded.iter().map(|e| e.ids().iter().map(|i| *i as i64).collect()).collect();
        // Texts of equal length go together, so that little time is lost on padding
        let mut order: Vec<usize> = (0..texts.len()).collect();
        order.sort_by_key(|i| std::cmp::Reverse(tokens[*i].len()));
        let batches = Mutex::new(order.chunks(BATCH));
        let done: Vec<Vec<(usize, Vec<f32>)>> = std::thread::scope(|scope| {
            let workers: Vec<_> = self.sessions.iter_mut().map(|session| {
                let (batches, tokens) = (&batches, &tokens);
                scope.spawn(move || -> Result<Vec<(usize, Vec<f32>)>, Failure> {
                    let mut mine = vec![];
                    loop {
                        let Some(batch) = batches.lock().unwrap().next() else { return Ok(mine) };
                        let vectors = run(session, &batch.iter().map(|i| &tokens[*i][..]).collect::<Vec<_>>())?;
                        mine.extend(batch.iter().copied().zip(vectors));
                    }
                })
            }).collect();
            workers.into_iter().map(|w| w.join().expect("the language model stopped")).collect::<Result<_, _>>()
        })?;
        let mut out = vec![vec![]; texts.len()];
        done.into_iter().flatten().for_each(|(i, v)| out[i] = v);
        Ok(out)
    }
}

fn run(session: &mut Session, batch: &[&[i64]]) -> Result<Vec<Vec<f32>>, Failure> {
    let (rows, width) = (batch.len(), batch.iter().map(|t| t.len()).max().unwrap_or(0));
    let (mut ids, mut mask) = (vec![0i64; rows * width], vec![0i64; rows * width]);
    for (r, tokens) in batch.iter().enumerate() {
        ids[r * width..][..tokens.len()].copy_from_slice(tokens);
        mask[r * width..][..tokens.len()].fill(1);
    }
    let shape = [rows, width];
    let output = session.run(ort::inputs![
        "input_ids" => Tensor::from_array((shape, ids))?,
        "attention_mask" => Tensor::from_array((shape, mask))?,
        "token_type_ids" => Tensor::from_array((shape, vec![0i64; rows * width]))?,
    ])?;
    let (_, values) = output[0].try_extract_tensor::<f32>()?;
    Ok(batch.iter().enumerate().map(|(r, tokens)| {
        let mut sum = vec![0f32; DIM];
        for word in values[r * width * DIM..][..tokens.len() * DIM].chunks_exact(DIM) {
            sum.iter_mut().zip(word).for_each(|(s, x)| *s += x);
        }
        unit(&sum)
    }).collect())
}
