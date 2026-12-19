//! A small OpenType feature language (a subset of .fea):
//!   @class = [a b c];
//!   feature liga { sub f i by f_i; } liga;      ligatures
//!   feature ss01 { sub a by a.alt; } ss01;      single / alternates
//!   feature calt { sub T a' by a.alt; } calt;   contextual
//!   feature kern { pos T o $var; } kern;        pair kerning, numbers or
//!                                               master variables ($name)

use crate::i18n::{tf, T};
use crate::model::Font;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub enum Value {
    Num(f64),
    Var(String),
}

#[derive(Clone, Debug)]
pub struct SubRule {
    pub backtrack: Vec<Vec<String>>,
    pub input: Vec<Vec<String>>,
    pub lookahead: Vec<Vec<String>>,
    pub output: Vec<String>,
    pub contextual: bool,
}

#[derive(Clone, Debug)]
pub struct PosRule {
    pub left: Vec<String>,
    pub right: Vec<String>,
    pub value: Value,
}

#[derive(Clone, Debug, Default)]
pub struct Feature {
    pub tag: String,
    pub subs: Vec<SubRule>,
    pub pos: Vec<PosRule>,
}

#[derive(Clone, Debug, Default)]
pub struct Parsed {
    pub features: Vec<Feature>,
    pub errors: Vec<String>,
}

fn tokenize(src: &str) -> Vec<(String, usize)> {
    let mut out = vec![];
    for (ln, line) in src.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("");
        let mut cur = String::new();
        for ch in line.chars() {
            if ch.is_whitespace() || ";[]{}'=".contains(ch) {
                if !cur.is_empty() {
                    out.push((std::mem::take(&mut cur), ln + 1));
                }
                if !ch.is_whitespace() {
                    out.push((ch.to_string(), ln + 1));
                }
            } else {
                cur.push(ch);
            }
        }
        if !cur.is_empty() {
            out.push((cur, ln + 1));
        }
    }
    out
}

pub fn parse(src: &str, font: &Font) -> Parsed {
    let toks = tokenize(src);
    let mut p = Parsed::default();
    let mut classes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut i = 0;
    let tok = |i: usize| toks.get(i).map(|t| t.0.as_str()).unwrap_or("");
    let line = |i: usize| toks.get(i).map(|t| t.1).unwrap_or(0);
    let known = |n: &str| font.find(n).is_some();
    let mut current: Option<Feature> = None;

    while i < toks.len() {
        let t = tok(i);
        if t.starts_with('@') && tok(i + 1) == "=" {
            let name = t.to_string();
            i += 2;
            let mut members = vec![];
            if tok(i) == "[" {
                i += 1;
                while i < toks.len() && tok(i) != "]" {
                    members.push(tok(i).to_string());
                    i += 1;
                }
                i += 1;
            }
            if tok(i) == ";" {
                i += 1;
            }
            classes.insert(name, members);
            continue;
        }
        if t == "feature" {
            let tag = tok(i + 1).to_string();
            if tok(i + 2) != "{" {
                p.errors.push(tf(T::ErrMissingBrace, &[("line", &line(i)), ("tag", &tag)]));
            }
            current = Some(Feature { tag, ..Default::default() });
            i += 3;
            continue;
        }
        if t == "}" {
            if let Some(f) = current.take() {
                if tok(i + 1) != f.tag {
                    p.errors.push(tf(T::ErrExpectedClose, &[("line", &line(i)), ("tag", &f.tag)]));
                }
                p.features.push(f);
            }
            i += 2;
            if tok(i) == ";" {
                i += 1;
            }
            continue;
        }
        if t == "sub" || t == "substitute" || t == "pos" || t == "position" {
            let is_sub = t.starts_with("sub");
            let start_line = line(i);
            i += 1;
            // read items until ';'
            let mut items: Vec<(Vec<String>, bool)> = vec![];
            let mut out_items: Vec<Vec<String>> = vec![];
            let mut after_by = false;
            let mut value: Option<Value> = None;
            while i < toks.len() && tok(i) != ";" {
                let t = tok(i);
                if t == "by" || t == "from" {
                    after_by = true;
                    i += 1;
                    continue;
                }
                let mut set: Vec<String> = vec![];
                if t == "[" {
                    i += 1;
                    while i < toks.len() && tok(i) != "]" {
                        set.push(tok(i).to_string());
                        i += 1;
                    }
                } else if t.starts_with('@') {
                    match classes.get(t) {
                        Some(c) => set = c.clone(),
                        None => p.errors.push(tf(T::ErrNoClass, &[("line", &line(i)), ("name", &t)])),
                    }
                } else if !is_sub && (t.starts_with('$') || t.parse::<f64>().is_ok()) {
                    value = Some(if let Some(v) = t.strip_prefix('$') { Value::Var(v.to_string()) } else { Value::Num(t.parse().unwrap()) });
                    i += 1;
                    continue;
                } else {
                    set.push(t.to_string());
                }
                i += 1;
                let marked = tok(i) == "'";
                if marked {
                    i += 1;
                }
                for g in &set {
                    if !known(g) {
                        p.errors.push(tf(T::ErrNoGlyph, &[("line", &line(i)), ("name", &g)]));
                    }
                }
                if after_by {
                    out_items.push(set);
                } else {
                    items.push((set, marked));
                }
            }
            i += 1; // ';'
            let Some(f) = current.as_mut() else {
                p.errors.push(tf(T::ErrOutsideFeature, &[("line", &start_line)]));
                continue;
            };
            if is_sub {
                let any_marked = items.iter().any(|x| x.1);
                let output: Vec<String> = out_items.into_iter().flatten().collect();
                if output.is_empty() || items.is_empty() {
                    p.errors.push(tf(T::ErrNeedsBy, &[("line", &start_line)]));
                    continue;
                }
                if any_marked {
                    let first = items.iter().position(|x| x.1).unwrap();
                    let last = items.iter().rposition(|x| x.1).unwrap();
                    f.subs.push(SubRule {
                        backtrack: items[..first].iter().map(|x| x.0.clone()).collect(),
                        input: items[first..=last].iter().map(|x| x.0.clone()).collect(),
                        lookahead: items[last + 1..].iter().map(|x| x.0.clone()).collect(),
                        output,
                        contextual: true,
                    });
                } else {
                    f.subs.push(SubRule { backtrack: vec![], input: items.into_iter().map(|x| x.0).collect(), lookahead: vec![], output, contextual: false });
                }
            } else {
                if items.len() != 2 || value.is_none() {
                    p.errors.push(tf(T::ErrPosForm, &[("line", &start_line)]));
                    continue;
                }
                if let Some(Value::Var(v)) = &value {
                    if font.masters.iter().all(|m| !m.vars.contains_key(v)) {
                        p.errors.push(tf(T::ErrNoVariable, &[("line", &start_line), ("name", &v)]));
                    }
                }
                f.pos.push(PosRule { left: items[0].0.clone(), right: items[1].0.clone(), value: value.unwrap() });
            }
            continue;
        }
        p.errors.push(tf(T::ErrUnknown, &[("line", &line(i)), ("name", &t)]));
        i += 1;
    }
    if let Some(f) = current {
        p.errors.push(tf(T::ErrUnclosed, &[("tag", &f.tag)]));
        p.features.push(f);
    }
    p
}

pub fn value_at(v: &Value, font: &Font, loc: f64) -> f64 {
    match v {
        Value::Num(n) => *n,
        Value::Var(name) => font.var_at(name, loc).unwrap_or(0.0),
    }
}

fn matches(set: &[String], g: &str) -> bool {
    set.iter().any(|s| s == g)
}

/// Apply the substitution features (in order) to a glyph-name run.
pub fn shape(parsed: &Parsed, enabled: &dyn Fn(&str) -> bool, mut run: Vec<String>) -> Vec<String> {
    for f in &parsed.features {
        if !enabled(&f.tag) {
            continue;
        }
        for r in &f.subs {
            let mut out: Vec<String> = vec![];
            let mut i = 0;
            while i < run.len() {
                let n = r.input.len();
                let fits_input = i + n <= run.len() && (0..n).all(|k| matches(&r.input[k], &run[i + k]));
                let fits_back = r.backtrack.len() <= i && r.backtrack.iter().rev().enumerate().all(|(k, set)| matches(set, &run[i - 1 - k]));
                let fits_ahead = i + n + r.lookahead.len() <= run.len() && r.lookahead.iter().enumerate().all(|(k, set)| matches(set, &run[i + n + k]));
                if fits_input && fits_back && fits_ahead {
                    if n == 1 && r.output.len() == r.input[0].len() && r.output.len() > 1 {
                        // class to class
                        let pos = r.input[0].iter().position(|s| s == &run[i]).unwrap();
                        out.push(r.output[pos].clone());
                    } else {
                        out.extend(r.output.iter().cloned());
                    }
                    i += n;
                } else {
                    out.push(run[i].clone());
                    i += 1;
                }
            }
            run = out;
        }
    }
    run
}

/// Extra kerning from `pos` rules at a design location.
pub fn pos_pairs(parsed: &Parsed, font: &Font, loc: f64) -> Vec<(String, String, f64)> {
    let mut v = vec![];
    for f in &parsed.features {
        for r in &f.pos {
            let val = value_at(&r.value, font, loc);
            for l in &r.left {
                for rr in &r.right {
                    v.push((l.clone(), rr.clone(), val));
                }
            }
        }
    }
    v
}

pub fn feature_tags(parsed: &Parsed) -> Vec<String> {
    parsed.features.iter().map(|f| f.tag.clone()).collect()
}
