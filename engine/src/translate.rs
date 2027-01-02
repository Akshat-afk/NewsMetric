//! Headlines in other languages, turned into English on this computer.
//!
//! Uses the small Opus-MT models (Helsinki-NLP, Apache 2.0). About 115 MB for each language, downloaded the first time a language is
//! needed. Nothing is sent to a translation service.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use icu_normalizer::{ComposingNormalizerBorrowed, DecomposingNormalizerBorrowed};
use ort::memory::Allocator;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::{Session, SessionInputValue};
use ort::value::{DynValue, Tensor};
use rayon::prelude::*;
use regex::Regex;
use serde_json::{Value, json};
use tokenizers::{DecodeOptions, EncodeOptions, Tokenizer};

use crate::article::Article;
use crate::embed::{Failure, environment};
use crate::rules::RULES;
use crate::text::shorten;

const LAYERS: usize = 6;
const HEADS: usize = 8;
const HEAD_SIZE: usize = 64;
const MAX_TOKENS: usize = 96;
const BATCH: usize = 16;
const BEAMS: usize = 4;
const THREADS: usize = 3; // the languages run side by side
const SURE: f64 = 0.5; // below this, half of the headlines checked by hand had lost their meaning

/// English, and how sure the model is, 0 to 1.
pub type Said = (String, f64);

pub struct Translator {
    arabic: bool,
    words: Tokenizer,
    encoder: Session,
    decoder: Session,
    end: i64,
    pad: i64,
}

impl Translator {
    pub fn open(language: &str) -> Result<Translator, Failure> {
        let folder = crate::models::folder(&crate::models::translation(language).ok_or("no model for this language")?)?;
        let read = |name: &str| -> Result<Value, Failure> { Ok(serde_json::from_slice(&std::fs::read(folder.join(name))?)?) };
        let (mut rules, config) = (read("tokenizer.json")?, read("config.json")?);
        rules["normalizer"] = json!({"type": "NFKC"}); // the file holds an empty entry that the library cannot read
        let environment = environment()?;
        let session = |name: &str| -> ort::Result<Session> {
            Ok(Session::builder(environment)?.with_optimization_level(GraphOptimizationLevel::Level3)?.with_intra_threads(THREADS)?
                .commit_from_file(folder.join("onnx").join(name))?)
        };
        let number = |name: &str| config[name].as_i64().ok_or_else(|| format!("{name} is missing in config.json"));
        Ok(Translator {
            arabic: language == "ar", words: tokenizers::from_bytes(serde_json::to_vec(&rules)?)?, end: number("eos_token_id")?, pad: number("pad_token_id")?,
            encoder: session("encoder_model_quantized.onnx")?, decoder: session("decoder_model_merged_quantized.onnx")?,
        })
    }

    /// In the order given. Texts of similar length are translated together, so little time goes into padding.
    pub fn say(&mut self, texts: &[String]) -> Result<Vec<Said>, Failure> {
        let texts: Vec<String> = texts.iter().map(|t| {
            let mut text = t.replace(['’', '‘'], "'"); // curly ones come back as commas
            if self.arabic { // The model garbles names it does not know. It copies most Latin words as they are, so give it those.
                RULES.arabic_names.iter().for_each(|(old, name)| text = old.replace(&text, &format!("$1 {name}")));
            }
            text
        }).collect();
        let tokens: Vec<Vec<i64>> = self.words.encode(texts, &EncodeOptions::default().without_padding().without_truncation()).wait()?.iter().map(|e| {
            let mut ids: Vec<i64> = e.ids().iter().map(|i| *i as i64).collect();
            if ids.len() > MAX_TOKENS {
                ids.truncate(MAX_TOKENS - 1);
                ids.push(self.end);
            }
            ids
        }).collect();
        let mut found = vec![(String::new(), 0.0); tokens.len()];
        let mut order: Vec<usize> = (0..tokens.len()).collect();
        order.sort_by_key(|i| tokens[*i].len());
        for chosen in order.chunks(BATCH) {
            for (i, (value, ids)) in chosen.iter().zip(self.batch(&chosen.iter().map(|i| &tokens[*i][..]).collect::<Vec<_>>())?) {
                found[*i] = (self.words.decode(&ids, &DecodeOptions::default())?.trim().to_string(), value.exp());
            }
        }
        Ok(found)
    }

    /// Beam search: keeps the BEAMS best sentences so far. Taking only the best next word garbles names.
    fn batch(&mut self, tokens: &[&[i64]]) -> Result<Vec<(f64, Vec<u32>)>, Failure> {
        let (count, longest) = (tokens.len(), tokens.iter().map(|t| t.len()).max().unwrap_or(0));
        let (rows, pad, end) = (count * BEAMS, self.pad as usize, self.end as usize);
        let padded = |repeat: usize, fill: i64, value: &dyn Fn(i64) -> i64| -> Vec<i64> {
            tokens.iter().flat_map(|t| std::iter::repeat_n(t, repeat)).flat_map(|t| t.iter().map(|i| value(*i)).chain(std::iter::repeat_n(fill, longest - t.len())).collect::<Vec<_>>()).collect()
        };
        let hidden = {
            let out = self.encoder.run(ort::inputs![
                "input_ids" => Tensor::from_array(([count, longest], padded(1, self.pad, &|i| i)))?,
                "attention_mask" => Tensor::from_array(([count, longest], padded(1, 0, &|_| 1)))?,
            ])?;
            let (shape, values) = out[0].try_extract_tensor::<f32>()?;
            let (size, width) = (longest * shape[2] as usize, shape[2] as usize);
            Tensor::from_array(([rows, longest, width], values.chunks_exact(size).flat_map(|row| std::iter::repeat_n(row, BEAMS)).flatten().copied().collect::<Vec<f32>>()))?
        };
        let mask = Tensor::from_array(([rows, longest], padded(BEAMS, 0, &|_| 1)))?;
        let mut past: HashMap<String, DynValue> = HashMap::new();
        for name in (0..LAYERS).flat_map(|n| ["decoder.key", "decoder.value", "encoder.key", "encoder.value"].map(|k| format!("{n}.{k}"))) {
            past.insert(name, Tensor::<f32>::new(&Allocator::default(), [rows, HEADS, 0, HEAD_SIZE])?.into_dyn());
        }
        let mut last = vec![self.pad; rows];
        let mut total: Vec<f64> = (0..rows).map(|r| if r % BEAMS == 0 { 0.0 } else { f64::NEG_INFINITY }).collect();
        let mut said: Vec<Vec<u32>> = vec![vec![]; rows];
        let mut best = vec![(f64::NEG_INFINITY, vec![]); count];
        for step in 0..MAX_TOKENS.min(2 * longest + 10) {
            let mut inputs: Vec<(String, SessionInputValue)> = vec![
                ("input_ids".into(), Tensor::from_array(([rows, 1], last.clone()))?.into()), ("encoder_hidden_states".into(), (&hidden).into()),
                ("encoder_attention_mask".into(), (&mask).into()), ("use_cache_branch".into(), Tensor::from_array(([1usize], vec![step > 0]))?.into())];
            inputs.extend(past.iter().map(|(name, value)| (format!("past_key_values.{name}"), value.into())));
            let mut out = self.decoder.run(inputs)?;
            let (shape, scores) = out["logits"].try_extract_tensor::<f32>()?;
            let words = shape[2] as usize;
            // How likely each row ends here, and its most likely next words. No sentence can use more than BEAMS of them
            let next: Vec<(f64, [(f64, usize); BEAMS])> = scores.par_chunks_exact(words).map(|row| {
                let top = row.iter().enumerate().filter(|(w, _)| *w != pad).fold(f32::MIN, |m, (_, s)| m.max(*s)) as f64;
                let (mut sum, mut keep) = (0.0, [(f64::NEG_INFINITY, 0); BEAMS]);
                for (w, s) in row.iter().enumerate().filter(|(w, _)| *w != pad) {
                    let s = *s as f64;
                    sum += (s - top).exp();
                    if w != end && s > keep[BEAMS - 1].0 {
                        let at = keep.partition_point(|k| k.0 >= s);
                        keep[at..].rotate_right(1);
                        keep[at] = (s, w);
                    }
                }
                let all = top + f64::ln(sum);
                (row[end] as f64 - all, keep.map(|(s, w)| (s - all, w)))
            }).collect();
            let (mut source, mut now) = (Vec::with_capacity(rows), Vec::with_capacity(rows));
            for i in 0..count {
                let mine = i * BEAMS..(i + 1) * BEAMS;
                for row in mine.clone() {
                    let value = (total[row] + next[row].0) / (step + 1) as f64;
                    if value > best[i].0 {
                        best[i] = (value, said[row].clone());
                    }
                }
                let mut joined: Vec<(f64, usize, usize)> = mine.flat_map(|row| next[row].1.map(|(s, w)| (total[row] + s, row, w))).collect();
                joined.sort_by(|a, b| b.0.total_cmp(&a.0));
                joined.truncate(BEAMS);
                source.extend(joined.iter().map(|j| (j.1, j.2)));
                now.extend(joined.iter().map(|j| j.0));
            }
            total = now;
            if (0..count).all(|i| total[i * BEAMS] / (step + 2) as f64 <= best[i].0) {
                break;
            }
            last = source.iter().map(|s| s.1 as i64).collect();
            said = source.iter().map(|(row, word)| { let mut s = said[*row].clone(); s.push(*word as u32); s }).collect();
            for n in 0..LAYERS {
                for kind in ["key", "value"] {
                    if step == 0 { // what was read from the source never changes, and is only returned by the first step
                        let name = format!("{n}.encoder.{kind}");
                        let value = out.remove(format!("present.{name}")).ok_or("the model gives no memory")?;
                        past.insert(name, value);
                    }
                    let name = format!("{n}.decoder.{kind}");
                    let (shape, values) = out[format!("present.{name}")].try_extract_tensor::<f32>()?;
                    let size = values.len() / rows;
                    let sorted: Vec<f32> = source.iter().flat_map(|(row, _)| &values[row * size..(row + 1) * size]).copied().collect();
                    past.insert(name, Tensor::from_array((shape.to_vec(), sorted))?.into_dyn());
                }
            }
        }
        Ok(best)
    }
}

/// Every number of two digits or more. Smaller ones are often spelled out in the other language.
fn numbers(text: &str) -> HashSet<String> {
    let plain = ComposingNormalizerBorrowed::new_nfkc().normalize(text);
    let digit = |c: char| [0x660u32, 0x6F0].iter().find_map(|zero| (c as u32).checked_sub(*zero).filter(|d| *d < 10)).or_else(|| c.to_digit(10));
    let large = RULES.get("large_number").hits(&plain); // 1.500 millones is 1.5 billion
    RULES.get("number").spans(&plain).into_iter().filter_map(|(a, b)| {
        let digits: String = plain[a..b].chars().filter_map(digit).filter_map(|d| char::from_digit(d, 10)).collect();
        let digits = digits.trim_start_matches('0');
        let digits = if large { digits.trim_end_matches('0') } else { digits };
        (digits.len() >= 2).then(|| digits.to_string())
    }).collect()
}

/// Most country names start alike in French and Spanish. The table holds those that do not, and all Arabic ones.
fn invented_place(source: &str, english: &str) -> bool {
    static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{M}").unwrap());
    static LATIN: LazyLock<Regex> = LazyLock::new(|| Regex::new("[a-z]{4}").unwrap());
    let plain = MARK.replace_all(&DecomposingNormalizerBorrowed::new_nfkd().normalize(&source.to_lowercase()), "").into_owned();
    RULES.countries_in(english).iter().any(|c| match RULES.foreign_places.iter().find(|(n, _)| *n == c) {
        Some((_, pattern)) => !pattern.hits(source),
        None => LATIN.is_match(&plain) && !plain.contains(&RULES.countries[c].0.chars().take(3).collect::<String>().to_lowercase()),
    })
}

/// A leader or group named in the original is missing or garbled, such as "Inganyahu".
fn lost_name(source: &str, english: &str) -> bool {
    let found: String = english.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == '_').collect();
    RULES.arabic_names.iter().any(|(old, name)| old.hits(source) && !found.contains(name.to_lowercase().replace('-', "").trim_end_matches('s')))
}

/// False when the model was unsure, numbers changed, a country was invented, a known name was lost, the text loops or nothing came out.
pub fn trustworthy(source: &str, english: &str, sure: f64) -> bool {
    let lower = english.to_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();
    let loops = words.len() >= 12 && words.iter().collect::<HashSet<_>>().len() * 2 < words.len();
    !words.is_empty() && sure >= SURE && !loops && numbers(source) == numbers(english) && !invented_place(source, english) && !lost_name(source, english)
}

/// English for each text, or None where the translation cannot be trusted.
pub fn translate(texts: &[String], language: &str, say: &mut dyn FnMut(&[String]) -> Result<Vec<Said>, Failure>) -> Result<Vec<Option<String>>, Failure> {
    if texts.is_empty() {
        return Ok(vec![]);
    }
    // The Arabic model stops at the first break in a headline, so each piece is translated by itself.
    let split = |text: &String| -> (Vec<String>, Vec<&str>) {
        let (mut pieces, mut marks, mut from) = (vec![], vec![], 0);
        for (begin, end) in if language == "ar" { RULES.get("arabic_break").spans(text) } else { vec![] } {
            pieces.push(text[from..begin].to_string());
            marks.push(if text[begin..end].contains(':') { ": " } else { ". " });
            from = end;
        }
        pieces.push(text[from..].to_string());
        pieces.retain(|p| !p.trim().is_empty());
        if pieces.is_empty() { (vec![text.clone()], marks) } else { (pieces, marks) }
    };
    let split: Vec<_> = texts.iter().map(split).collect();
    let mut found = say(&split.iter().flat_map(|(pieces, _)| pieces.clone()).collect::<Vec<_>>())?.into_iter();
    Ok(texts.iter().zip(split).map(|(text, (pieces, marks))| {
        let parts: Vec<Said> = found.by_ref().take(pieces.len()).collect();
        let without_tail = |t: &str| RULES.get("translation_tail").replace(t, "").trim().to_string(); // left over from what the models were trained on
        let mut english = without_tail(&parts.first()?.0);
        for (mark, (piece, _)) in marks.into_iter().chain(std::iter::repeat(". ")).zip(&parts[1..]) {
            english = format!("{}{mark}{}", english.trim_end_matches('.'), without_tail(piece));
        }
        if language == "ar" && RULES.get("trump").hits(text) {
            english = RULES.get("not_trump").replace(&english, "Trump");
        }
        english = english.replace(" &apos; ", "'");
        trustworthy(text, &english, parts.iter().map(|p| p.1).fold(f64::MAX, f64::min)).then_some(english)
    }).collect())
}

/// (title, summary) in English for each article. The title is "" where it could not be trusted, the summary too.
pub fn translate_articles(articles: &[Article], language: &str) -> Result<Vec<(String, String)>, Failure> {
    let mut translator = Translator::open(language)?;
    let mut say = |texts: &[String]| translator.say(texts);
    let titles = translate(&articles.iter().map(|a| a.title.clone()).collect::<Vec<_>>(), language, &mut say)?;
    let kept: Vec<usize> = (0..articles.len()).filter(|i| titles[*i].as_ref().is_some_and(|t| !t.is_empty())).collect();
    let summaries = translate(&kept.iter().map(|i| shorten(&articles[*i].summary, 200)).collect::<Vec<_>>(), language, &mut say)?;
    let mut done = vec![(String::new(), String::new()); articles.len()];
    for (i, summary) in kept.into_iter().zip(summaries) {
        done[i] = (titles[i].clone().unwrap_or_default(), summary.unwrap_or_default());
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faithful_translations_pass() {
        for (source, english) in [
            ("Al menos 23 muertos en un accidente en Turquía", "At least 23 dead in an accident in Turkey"), ("Desvían chips por 2.500 millones de dólares", "Chips worth $2.5 billion diverted"),
            ("Le SMIG grimpe à 82 500 FCFA en Côte d’Ivoire", "The minimum wage climbs to 82,500 FCFA in Ivory Coast"), ("مقتل ١٥ فلسطينياً في غزة", "15 Palestinians killed in Gaza"),
            ("Le Groenland vote", "Greenland votes"),
        ] {
            assert!(trustworthy(source, english, 1.0), "{source}");
        }
    }

    #[test]
    fn a_wrong_translation_is_worse_than_none() {
        let loops = format!("Sudan: {}", "U.S. ".repeat(20));
        for (source, english, sure) in [
            ("12.5 مليار دولار تضع ليكرز على أعتاب صفقة", "$123 billion puts Lakers close to a deal", 0.9), ("Deshielos en Atacama y Coquimbo", "Dishes in the city of Beijing and Coquimbo", 0.9),
            ("Un an après le putsch manqué au Bénin", "A year after the failed Vietnamese in Benin", 0.9), ("Soudan : une attaque de drones", &loops, 0.9),
            ("إسرائيل.. تحرك لمنع نتنياهو من رئاسة الحكومة", "Israel. Move to stop the Inganyahu from heading the government", 0.9),
            ("El Ceuta pretende cuatro refuerzos", "Four reinforcements are sought by the Grain", 0.3), ("Una noticia", "", 0.9), ("La Norvège vote", "Greenland votes", 0.9),
        ] {
            assert!(!trustworthy(source, english, sure), "{source}");
        }
    }

    #[test]
    fn arabic_is_translated_in_pieces_and_names_are_repaired() {
        let mut asked = 0;
        let mut say = |texts: &[String]| { asked += texts.len(); Ok(vec![("Trimb".to_string(), 0.9), ("There is nothing imminent about Iran".to_string(), 0.9)]) };
        assert_eq!(translate(&["ترامب: لا يوجد شيء وشيك بخصوص إيران".to_string()], "ar", &mut say).unwrap(), [Some("Trump: There is nothing imminent about Iran".to_string())]);
        assert_eq!(asked, 2);
    }
}
