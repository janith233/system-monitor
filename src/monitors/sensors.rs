// LibreHardwareMonitor CSV reader. All filesystem work runs off the GUI thread.
use crate::config::{SENSOR_FOLDER, SENSOR_STALE_SECONDS, TEMPERATURE_REFRESH_INTERVAL};
use csv::{ReaderBuilder, StringRecord};
use std::{
    collections::{HashMap, VecDeque},
    fs::{self, File},
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant, SystemTime},
};

const WINDOW: u64 = 64 * 1024;
const LIMIT: usize = 60;
type ResultOf<T> = Result<T, Box<dyn std::error::Error>>;

#[derive(Debug)]
pub struct Reading {
    pub id: String,
    pub name: String,
    pub unit: &'static str,
    pub value: Option<f64>,
    pub history: VecDeque<f64>,
}

struct Sample {
    path: PathBuf,
    timestamp: String,
    modified: SystemTime,
    values: Vec<Reading>,
}

fn classify(id: &str, name: &str) -> Option<&'static str> {
    let label = name.to_ascii_lowercase();
    let kind = id.rsplit('/').nth(1)?;
    match kind {
        "temperature"
            if ![
                "distance",
                "tjmax",
                "limit",
                "resolution",
                "warning",
                "critical",
                "threshold",
                "trip point",
            ]
            .iter()
            .any(|s| label.contains(*s)) =>
        {
            Some("°C")
        }
        "clock" => Some("MHz"),
        "power" => Some("W"),
        "fan" => Some("RPM"),
        _ => None,
    }
}

fn record(bytes: &[u8]) -> ResultOf<StringRecord> {
    let mut parser = ReaderBuilder::new().has_headers(false).from_reader(bytes);
    Ok(parser.records().next().ok_or("Empty CSV record")??)
}

// LHM writes two header lines, then one numeric record per line.
// A final row without a line break may still be in progress.
fn read_sample(path: &Path) -> ResultOf<Sample> {
    let mut file = File::open(path)?;
    let meta = file.metadata()?;
    let end = meta.len();
    let mut header = BufReader::new((&mut file).take(WINDOW * 2));
    let mut ids = Vec::new();
    let mut names = Vec::new();
    header.read_until(b'\n', &mut ids)?;
    header.read_until(b'\n', &mut names)?;
    drop(header);
    let start = (ids.len() + names.len()) as u64;
    let ids = record(&ids)?;
    let names = record(&names)?;
    if names.get(0) != Some("Time") || names.len() != ids.len() || start >= end {
        return Err("Waiting for two LHM headers and a reading".into());
    }
    let offset = start.max(end.saturating_sub(WINDOW));
    file.seek(SeekFrom::Start(offset))?;
    let mut tail = vec![0; (end - offset) as usize];
    file.read_exact(&mut tail)?;
    let last = tail
        .iter()
        .rposition(|b| *b == b'\n')
        .ok_or("Waiting for a complete row")?;
    let mut lines = tail[..last].split(|b| *b == b'\n');
    if offset > start {
        lines.next();
    }
    for line in lines.rev().take(4) {
        let Ok(row) = record(line) else { continue };
        if row.len() != ids.len() || row[0].trim().is_empty() || &row[0] == "Time" {
            continue;
        }
        let mut values = Vec::new();
        for i in 1..ids.len() {
            let id = &ids[i];
            let Some(unit) = classify(id, &names[i]) else {
                continue;
            };
            let device = id.trim_start_matches('/').split('/').next().unwrap_or("");
            let value = row[i].trim().parse::<f64>().ok().filter(|v| v.is_finite());
            values.push(Reading {
                id: id.to_owned(),
                name: format!("{} · {}", device, &names[i]),
                unit,
                value,
                history: VecDeque::new(),
            });
        }
        if values.is_empty() {
            return Err("No supported sensor columns".into());
        }
        return Ok(Sample {
            path: path.to_owned(),
            timestamp: row[0].to_owned(),
            modified: meta.modified()?,
            values,
        });
    }
    Err("No complete matching row in the latest 64 KiB".into())
}

fn latest(dir: &Path) -> ResultOf<Sample> {
    let (_, path) = fs::read_dir(dir)?
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let name = path.file_name()?.to_str()?.to_ascii_lowercase();
            if !name.starts_with("librehardwaremonitorlog-") || !name.ends_with(".csv") {
                return None;
            }
            let meta = path.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            Some((meta.modified().ok()?, path))
        })
        .max()
        .ok_or("No LibreHardwareMonitor CSV found")?;
    read_sample(&path)
}

pub struct Sensors {
    rx: Receiver<Result<Sample, String>>,
    stop: Sender<()>,
    current: Option<Sample>,
    changed: Instant,
    error: Option<String>,
}

impl Sensors {
    pub fn new() -> Self {
        let dir = std::env::var_os("LHM_LOG_DIR")
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|home| home.join(SENSOR_FOLDER)))
            .unwrap_or_default();
        let (tx, rx) = mpsc::sync_channel(1);
        let (stop, quit) = mpsc::channel();
        thread::spawn(move || {
            loop {
                let data = if dir.as_os_str().is_empty() {
                    Err("CSV input disabled".to_owned())
                } else {
                    latest(&dir).map_err(|e| format!("Sensor log: {e}. Check LHM_LOG_DIR."))
                };
                if tx.send(data).is_err() {
                    break;
                }
                if !matches!(
                    quit.recv_timeout(Duration::from_secs(TEMPERATURE_REFRESH_INTERVAL)),
                    Err(mpsc::RecvTimeoutError::Timeout)
                ) {
                    break;
                }
            }
        });
        Self {
            rx,
            stop,
            current: None,
            changed: Instant::now(),
            error: None,
        }
    }

    pub fn poll(&mut self) {
        let Ok(result) = self.rx.try_recv() else {
            return;
        };
        let mut next = match result {
            Ok(s) => s,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        self.error = None;
        let mut histories = HashMap::new();
        // The logger may rotate files when the exported sensor list changes.
        // The timestamp identifies a sample, and the identifier identifies a sensor.
        if let Some(old) = &mut self.current {
            if old.timestamp == next.timestamp {
                return;
            }
            if old.path != next.path && std::env::var_os("LHM_TRACE").is_some() {
                eprintln!("Sensor log rotated at {}", next.timestamp);
            }
            if self.changed.elapsed().as_secs() < SENSOR_STALE_SECONDS {
                for r in old.values.drain(..) {
                    histories.insert(r.id, r.history);
                }
            }
        }
        for r in &mut next.values {
            if let Some(v) = r.value {
                r.history = histories.remove(&r.id).unwrap_or_default();
                if r.history.len() >= LIMIT {
                    r.history.pop_front();
                }
                r.history.push_back(v);
            }
        }
        self.changed = Instant::now();
        self.current = Some(next);
    }

    pub fn live(&self) -> Result<(&str, &[Reading]), &str> {
        if let Some(e) = &self.error {
            return Err(e.as_str());
        }
        let sample = self.current.as_ref().ok_or("Waiting for CSV data")?;
        let age = sample
            .modified
            .elapsed()
            .map_err(|_| "Check the log file clock")?;
        if age.as_secs() >= SENSOR_STALE_SECONDS
            || self.changed.elapsed().as_secs() >= SENSOR_STALE_SECONDS
        {
            return Err("CSV is stale. Check that Log Sensors is enabled.");
        }
        Ok((&sample.timestamp, &sample.values))
    }
}

impl Drop for Sensors {
    fn drop(&mut self) {
        let _ = self.stop.send(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_limits_and_handles_partial_rows() {
        let path = std::env::temp_dir().join(format!("lhm-test-{}.csv", std::process::id()));
        let data = ",/intelcpu/0/temperature/18,/nvme/0/temperature/10,/gpu/0/clock/0,/cpu/0/temperature/20\nTime,\"CPU Package\",Warning Temperature,GPU Core,Distance to TjMax\nfirst,60,86,100,50\nsecond,70,86,200,40";
        fs::write(&path, data).unwrap();
        let s = read_sample(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(s.timestamp, "first");
        assert_eq!(s.values.len(), 2);
        assert_eq!(s.values[0].value, Some(60.0));
        assert_eq!(s.values[1].unit, "MHz");
    }

    #[test]
    fn reads_large_log_and_skips_invalid_values() {
        let dir = std::env::temp_dir().join(format!("lhm-rotation-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let log = dir.join("LibreHardwareMonitorLog-demo-4.csv");
        let mut data = String::from(
            ",/intelcpu/0/temperature/18,/gpu/0/clock/0\r\nTime,CPU Package,GPU Core\r\n",
        );
        data.push_str(&"older,56,100\r\n".repeat(6000));
        data.push_str("latest,60,NaN\r\nshort,1\r\npartial,70,200");
        fs::write(&log, data).unwrap();
        let sample = latest(&dir).unwrap();
        fs::remove_file(&log).unwrap();
        fs::remove_dir(&dir).unwrap();
        assert_eq!(sample.timestamp, "latest");
        assert_eq!(sample.values[0].value, Some(60.0));
        assert_eq!(sample.values[1].value, None);
    }

    #[test]
    fn stale_data_is_hidden_and_history_is_bounded() {
        let (tx, rx) = mpsc::sync_channel(1);
        let (stop, _quit) = mpsc::channel();
        let mut sensors = Sensors {
            rx,
            stop,
            current: None,
            changed: Instant::now(),
            error: None,
        };
        for i in 0..65 {
            let sample = Sample {
                path: PathBuf::from("test.csv"),
                timestamp: i.to_string(),
                modified: SystemTime::now(),
                values: vec![Reading {
                    id: "/intelcpu/0/temperature/18".into(),
                    name: "CPU Package".into(),
                    unit: "°C",
                    value: Some(i as f64),
                    history: VecDeque::new(),
                }],
            };
            assert!(tx.send(Ok(sample)).is_ok());
            sensors.poll();
        }
        let (_, rows) = sensors.live().unwrap();
        assert_eq!(rows[0].history.len(), LIMIT);
        assert_eq!(rows[0].history.front(), Some(&5.0));
        sensors.current.as_mut().unwrap().modified = SystemTime::UNIX_EPOCH;
        assert!(sensors.live().is_err());
    }

    #[test]
    fn history_survives_rotation_and_column_reordering() {
        let (tx, rx) = mpsc::sync_channel(1);
        let (stop, _quit) = mpsc::channel();
        let mut sensors = Sensors {
            rx,
            stop,
            current: None,
            changed: Instant::now(),
            error: None,
        };
        let sequence = [
            (49, "14:26:32"),
            (50, "14:26:37"),
            (50, "14:26:42"),
            (50, "14:26:47"),
            (51, "14:26:52"),
            (51, "14:26:57"),
            (51, "14:27:02"),
            (51, "14:27:07"),
            (52, "14:27:12"),
        ];
        let dir = std::env::temp_dir().join(format!("lhm-history-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let cpu = "/intelcpu/0/temperature/18";
        let gpu = "/gpu/0/clock/0";
        for (i, (file, stamp)) in sequence.into_iter().enumerate() {
            let path = dir.join(format!("LibreHardwareMonitorLog-2026-12-17-{file}.csv"));
            let temp = 50 + i;
            let data = if file % 2 == 0 {
                format!(",{gpu},{cpu}\nTime,GPU Core,CPU Package\n{stamp},100,{temp}\n")
            } else {
                format!(",{cpu},{gpu}\nTime,CPU Package,GPU Core\n{stamp},{temp},100\n")
            };
            fs::write(&path, data).unwrap();
            // Simulate polling twice before the next logged reading.
            for _ in 0..2 {
                assert!(tx.send(Ok(read_sample(&path).unwrap())).is_ok());
                sensors.poll();
            }
        }
        let (_, rows) = sensors.live().unwrap();
        let history = &rows.iter().find(|r| r.id == cpu).unwrap().history;
        assert_eq!(history.len(), 9);
        assert_eq!(history.front(), Some(&50.0));
        assert_eq!(history.back(), Some(&58.0));
        for file in 49..=52 {
            fs::remove_file(dir.join(format!("LibreHardwareMonitorLog-2026-12-17-{file}.csv")))
                .unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }
}
