//! Temperature sensors from Linux sysfs.

use std::fs;
use std::path::{Path, PathBuf};

use crate::models::{round1, TempSensor, ThermalInfo};

/// Read the host sensors. Reports unavailable on non-Linux systems.
pub fn collect() -> ThermalInfo {
    if cfg!(target_os = "linux") {
        read_from(Path::new("/sys/class"))
    } else {
        ThermalInfo::default()
    }
}

fn read_text(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// Sysfs reports millidegrees; implausible readings are dropped.
fn read_temp(path: &Path) -> Option<f64> {
    let celsius = read_text(path)?.parse::<f64>().ok()? / 1000.0;
    (celsius > 0.0 && celsius < 150.0).then(|| round1(celsius))
}

fn entries(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = read
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    paths
}

/// `class_dir` is `/sys/class`, or a fixture directory in tests.
pub fn read_from(class_dir: &Path) -> ThermalInfo {
    let mut sensors = Vec::new();

    for chip in entries(&class_dir.join("hwmon"), "hwmon") {
        let chip_name = read_text(&chip.join("name")).unwrap_or_else(|| "hwmon".to_string());
        for input in entries(&chip, "temp") {
            let Some(file) = input.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(channel) = file.strip_suffix("_input") else {
                continue;
            };
            let Some(temp_c) = read_temp(&input) else {
                continue;
            };
            let label = read_text(&chip.join(format!("{channel}_label")))
                .map_or_else(|| chip_name.clone(), |l| format!("{chip_name} {l}"));
            sensors.push(TempSensor { label, temp_c });
        }
    }

    for zone in entries(&class_dir.join("thermal"), "thermal_zone") {
        let Some(temp_c) = read_temp(&zone.join("temp")) else {
            continue;
        };
        let label = read_text(&zone.join("type")).unwrap_or_else(|| "zone".to_string());
        sensors.push(TempSensor { label, temp_c });
    }

    sensors.sort_by(|a, b| b.temp_c.total_cmp(&a.temp_c));
    ThermalInfo {
        available: !sensors.is_empty(),
        max_temp_c: sensors.first().map_or(0.0, |s| s.temp_c),
        sensors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_hwmon_and_thermal_zones() {
        let dir = tempfile::tempdir().unwrap();
        let chip = dir.path().join("hwmon").join("hwmon0");
        let zone = dir.path().join("thermal").join("thermal_zone0");
        fs::create_dir_all(&chip).unwrap();
        fs::create_dir_all(&zone).unwrap();
        fs::write(chip.join("name"), "coretemp\n").unwrap();
        fs::write(chip.join("temp1_input"), "52000\n").unwrap();
        fs::write(chip.join("temp1_label"), "Package\n").unwrap();
        fs::write(chip.join("temp2_input"), "garbage").unwrap();
        fs::write(zone.join("temp"), "48500\n").unwrap();
        fs::write(zone.join("type"), "acpitz\n").unwrap();

        let info = read_from(dir.path());
        assert!(info.available);
        assert_eq!(info.max_temp_c, 52.0);
        assert_eq!(info.sensors.len(), 2);
        assert_eq!(info.sensors[0].label, "coretemp Package");
    }

    #[test]
    fn missing_sysfs_degrades() {
        let dir = tempfile::tempdir().unwrap();
        let info = read_from(&dir.path().join("nope"));
        assert!(!info.available);
        assert_eq!(info.max_temp_c, 0.0);
        assert!(info.sensors.is_empty());
    }
}
