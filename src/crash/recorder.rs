//! "Black box" flight recorder: keeps the last minutes of every top-level sensor
//! in memory and in small rotating CSV segments on disk, so the data survives a
//! blue screen or power loss and can be analysed after the next start.

use crate::model::{Hardware, HardwareKind, SensorKind, Unit};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

/// Rows per segment file (1 row per sample).
const SEG_ROWS: usize = 240;
/// Segment files kept on disk (current + previous ones).
const SEG_KEEP: usize = 3;
/// Flush + fsync every N rows so a sudden crash loses at most a few seconds.
const SYNC_EVERY: usize = 3;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColumnMeta {
    pub id: String,
    pub hw: String,
    pub hw_kind: HardwareKind,
    pub name: String,
    pub kind: SensorKind,
    pub unit: Unit,
}

/// A window of recorded samples. `values[row][col]`, NaN = no reading.
#[derive(Clone, Debug, Default)]
pub struct Recording {
    pub columns: Vec<ColumnMeta>,
    pub times: Vec<i64>,
    pub values: Vec<Vec<f32>>,
}

impl Recording {
    pub fn is_empty(&self) -> bool {
        self.times.is_empty()
    }

    pub fn end_ms(&self) -> Option<i64> {
        self.times.last().copied()
    }

    /// Rows whose timestamp is >= `t0`.
    pub fn first_row_since(&self, t0: i64) -> usize {
        self.times.iter().position(|&t| t >= t0).unwrap_or(self.times.len())
    }

    /// Export as a spreadsheet-friendly CSV (UTF-8 BOM, readable headers).
    pub fn write_csv(&self, path: &Path) -> std::io::Result<()> {
        let mut out = BufWriter::new(File::create(path)?);
        out.write_all("\u{FEFF}".as_bytes())?;
        let mut header = vec!["Time".to_string()];
        for c in &self.columns {
            let unit = c.unit.suffix(false);
            let label = if unit.is_empty() { format!("{} / {}", c.hw, c.name) } else { format!("{} / {} [{}]", c.hw, c.name, unit) };
            header.push(csv_escape(&label));
        }
        writeln!(out, "{}", header.join(","))?;
        for (t, row) in self.times.iter().zip(&self.values) {
            let ts = chrono::DateTime::from_timestamp_millis(*t)
                .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string())
                .unwrap_or_default();
            let mut line = vec![ts];
            line.extend(row.iter().map(|v| fmt_num(*v)));
            writeln!(out, "{}", line.join(","))?;
        }
        out.flush()
    }
}

fn csv_escape(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn fmt_num(v: f32) -> String {
    if !v.is_finite() {
        return String::new();
    }
    let s = format!("{:.2}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

struct Segment {
    out: BufWriter<File>,
    rows: usize,
    unsynced: usize,
}

pub struct BlackBox {
    dir: PathBuf,
    cols: Vec<ColumnMeta>,
    mem: VecDeque<(i64, Vec<f32>)>,
    cap: usize,
    seg: Option<Segment>,
    seg_index: u64,
}

fn columns_of(hw: &[Hardware]) -> Vec<ColumnMeta> {
    let mut out = Vec::new();
    for h in hw {
        for g in &h.groups {
            for s in &g.sensors {
                out.push(ColumnMeta {
                    id: s.id.clone(),
                    hw: h.name.clone(),
                    hw_kind: h.kind,
                    name: s.name.clone(),
                    kind: s.kind,
                    unit: s.unit,
                });
            }
        }
    }
    out
}

fn values_of(hw: &[Hardware]) -> Vec<f32> {
    let mut out = Vec::new();
    for h in hw {
        for g in &h.groups {
            for s in &g.sensors {
                out.push(s.value.map(|v| v as f32).unwrap_or(f32::NAN));
            }
        }
    }
    out
}

fn same_ids(a: &[ColumnMeta], hw: &[Hardware]) -> bool {
    let mut i = 0;
    for h in hw {
        for g in &h.groups {
            for s in &g.sensors {
                if a.get(i).map(|c| c.id.as_str()) != Some(s.id.as_str()) {
                    return false;
                }
                i += 1;
            }
        }
    }
    i == a.len()
}

impl BlackBox {
    /// `window_secs` of history are kept in memory (at the current sample rate).
    pub fn new(dir: PathBuf, window_rows: usize) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        let seg_index = segment_files(&dir).last().map(|(n, _)| n + 1).unwrap_or(0);
        Self { dir, cols: Vec::new(), mem: VecDeque::new(), cap: window_rows.max(30), seg: None, seg_index }
    }

    pub fn record(&mut self, t_ms: i64, hw: &[Hardware]) {
        if !same_ids(&self.cols, hw) {
            let new_cols = columns_of(hw);
            // Re-align the in-memory rows to the new column set.
            let map: Vec<Option<usize>> = new_cols.iter().map(|c| self.cols.iter().position(|o| o.id == c.id)).collect();
            for (_, row) in self.mem.iter_mut() {
                *row = map.iter().map(|m| m.and_then(|i| row.get(i).copied()).unwrap_or(f32::NAN)).collect();
            }
            self.cols = new_cols;
            self.seg = None; // new header => new segment
        }
        let vals = values_of(hw);
        self.write_row(t_ms, &vals);
        self.mem.push_back((t_ms, vals));
        while self.mem.len() > self.cap {
            self.mem.pop_front();
        }
    }

    fn write_row(&mut self, t_ms: i64, vals: &[f32]) {
        if self.seg.as_ref().map(|s| s.rows >= SEG_ROWS).unwrap_or(true) {
            self.rotate();
        }
        let Some(seg) = self.seg.as_mut() else { return };
        let mut line = t_ms.to_string();
        for v in vals {
            line.push(',');
            line.push_str(&fmt_num(*v));
        }
        let _ = writeln!(seg.out, "{}", line);
        seg.rows += 1;
        seg.unsynced += 1;
        if seg.unsynced >= SYNC_EVERY {
            seg.unsynced = 0;
            let _ = seg.out.flush();
            let _ = seg.out.get_ref().sync_data();
        }
    }

    fn rotate(&mut self) {
        if let Some(mut s) = self.seg.take() {
            let _ = s.out.flush();
        }
        let path = self.dir.join(format!("seg_{:08}.csv", self.seg_index));
        self.seg_index += 1;
        if let Ok(f) = File::create(&path) {
            let mut out = BufWriter::new(f);
            let header = serde_json::to_string(&self.cols).unwrap_or_else(|_| "[]".into());
            let _ = writeln!(out, "#{}", header);
            self.seg = Some(Segment { out, rows: 0, unsynced: SYNC_EVERY });
        }
        let files = segment_files(&self.dir);
        if files.len() > SEG_KEEP {
            for (_, p) in &files[..files.len() - SEG_KEEP] {
                let _ = std::fs::remove_file(p);
            }
        }
    }

    /// The in-memory window as a recording (for incidents detected while running).
    pub fn snapshot(&self) -> Recording {
        Recording {
            columns: self.cols.clone(),
            times: self.mem.iter().map(|(t, _)| *t).collect(),
            values: self.mem.iter().map(|(_, v)| v.clone()).collect(),
        }
    }

    pub fn flush(&mut self) {
        if let Some(s) = self.seg.as_mut() {
            let _ = s.out.flush();
            let _ = s.out.get_ref().sync_data();
        }
    }
}

fn segment_files(dir: &Path) -> Vec<(u64, PathBuf)> {
    let mut v: Vec<(u64, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let n = name.strip_prefix("seg_")?.strip_suffix(".csv")?.parse().ok()?;
            Some((n, e.path()))
        })
        .collect();
    v.sort_by_key(|(n, _)| *n);
    v
}

/// Load everything the previous session left on disk.
pub fn load_dir(dir: &Path) -> Recording {
    let mut rec = Recording::default();
    for (_, path) in segment_files(dir) {
        let Ok(f) = File::open(&path) else { continue };
        let mut lines = BufReader::new(f).lines();
        let Some(Ok(head)) = lines.next() else { continue };
        let Ok(cols) = serde_json::from_str::<Vec<ColumnMeta>>(head.trim_start_matches('#')) else { continue };
        // Map this segment's columns into the merged column set.
        let map: Vec<usize> = cols
            .iter()
            .map(|c| match rec.columns.iter().position(|o| o.id == c.id) {
                Some(i) => i,
                None => {
                    rec.columns.push(c.clone());
                    for row in rec.values.iter_mut() {
                        row.push(f32::NAN);
                    }
                    rec.columns.len() - 1
                }
            })
            .collect();
        for line in lines.map_while(Result::ok) {
            let mut parts = line.split(',');
            let Some(t) = parts.next().and_then(|t| t.parse::<i64>().ok()) else { continue };
            let mut row = vec![f32::NAN; rec.columns.len()];
            for (i, p) in parts.enumerate() {
                if let (Some(&ci), Ok(v)) = (map.get(i), p.parse::<f32>()) {
                    row[ci] = v;
                }
            }
            rec.times.push(t);
            rec.values.push(row);
        }
    }
    rec
}

pub fn clear_dir(dir: &Path) {
    for (_, p) in segment_files(dir) {
        let _ = std::fs::remove_file(p);
    }
}
