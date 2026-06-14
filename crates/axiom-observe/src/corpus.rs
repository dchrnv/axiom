use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Clone, Deserialize)]
pub struct CorpusEntry {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub content: String,
    /// Путь к .txt файлу (относительно YAML или абсолютный). Альтернатива `content`.
    #[serde(default)]
    pub content_file: Option<String>,
    #[serde(default)]
    pub expected_subsystem: Option<String>,
    pub inject_every: u64,
    pub inject_count: u32,
    #[serde(default)]
    pub start_at_tick: u64,
}

impl CorpusEntry {
    pub fn injection_ticks(&self) -> Vec<u64> {
        (0..self.inject_count)
            .map(|i| self.start_at_tick + i as u64 * self.inject_every)
            .collect()
    }
}

/// Конфиг для батч-импорта .txt файлов из директории.
#[derive(Debug, Deserialize)]
pub struct TextsDirConfig {
    /// Путь к директории с .txt файлами (относительно YAML).
    pub path: String,
    /// Ожидаемая подсистема для всех текстов в директории.
    #[serde(default)]
    pub subsystem: Option<String>,
    /// inject_every для всех текстов (переопределяет corpus-level inject_every_default).
    #[serde(default)]
    pub inject_every: Option<u64>,
    /// inject_count для всех текстов.
    #[serde(default)]
    pub inject_count: Option<u32>,
}

fn default_snapshot_every() -> u64 { 100 }
fn default_shards() -> usize { 1 }
fn default_inject_every() -> u64 { 50 }
fn default_inject_count() -> u32 { 200 }

#[derive(Debug, Deserialize)]
pub struct Corpus {
    pub ticks_total: u64,
    #[serde(default = "default_snapshot_every")]
    pub snapshot_every: u64,
    #[serde(default)]
    pub max_tokens_per_domain: Option<usize>,
    #[serde(default = "default_shards")]
    pub shards: usize,
    /// Дефолтный inject_every для texts_dir (если не задан в TextsDirConfig).
    #[serde(default = "default_inject_every")]
    pub inject_every_default: u64,
    /// Дефолтный inject_count для texts_dir.
    #[serde(default = "default_inject_count")]
    pub inject_count_default: u32,
    /// Явные тексты (content или content_file).
    #[serde(default)]
    pub texts: Vec<CorpusEntry>,
    /// Батч-импорт .txt файлов из директорий.
    #[serde(default)]
    pub texts_dir: Vec<TextsDirConfig>,
    /// Seed-файл для инъекции перед прогоном (путь относительно YAML).
    #[serde(default)]
    pub seed_file: Option<String>,
}

impl Corpus {
    pub fn from_yaml(yaml_path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let raw = std::fs::read_to_string(yaml_path)?;
        let mut corpus: Corpus = serde_yaml::from_str(&raw)?;
        let base = yaml_path.parent().unwrap_or(Path::new("."));

        // Resolve content_file в texts
        for entry in &mut corpus.texts {
            if entry.content.is_empty() {
                if let Some(ref file) = entry.content_file {
                    let p = base.join(file);
                    entry.content = std::fs::read_to_string(&p)
                        .map_err(|e| format!("content_file {}: {}", p.display(), e))?;
                }
            }
        }

        // Загрузить texts_dir
        let inject_every_default = corpus.inject_every_default;
        let inject_count_default = corpus.inject_count_default;
        let mut tick_offset = corpus.texts.iter()
            .map(|e| e.start_at_tick)
            .max()
            .map(|t| t + 1000)
            .unwrap_or(0);

        for dir_cfg in &corpus.texts_dir {
            let dir_path = base.join(&dir_cfg.path);
            let inject_every = dir_cfg.inject_every.unwrap_or(inject_every_default);
            let inject_count = dir_cfg.inject_count.unwrap_or(inject_count_default);

            let mut entries = load_txt_dir(&dir_path, &dir_cfg.subsystem, inject_every, inject_count)?;

            // Stagger start_at_tick чтобы тексты не инжектировались одновременно
            for (i, entry) in entries.iter_mut().enumerate() {
                entry.start_at_tick = tick_offset + i as u64 * inject_every;
            }
            tick_offset += entries.len() as u64 * inject_every + 1000;

            corpus.texts.extend(entries);
        }

        Ok(corpus)
    }
}

fn load_txt_dir(
    dir: &Path,
    subsystem: &Option<String>,
    inject_every: u64,
    inject_count: u32,
) -> Result<Vec<CorpusEntry>, Box<dyn std::error::Error>> {
    if !dir.exists() {
        return Err(format!("texts_dir не найдена: {}", dir.display()).into());
    }

    let mut entries = Vec::new();
    let mut paths: Vec<_> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| matches!(
            p.extension().and_then(|e| e.to_str()),
            Some("txt") | Some("md")
        ))
        .collect();
    paths.sort(); // детерминированный порядок

    for path in paths {
        let content = std::fs::read_to_string(&path)
            .map_err(|e| format!("txt {}: {}", path.display(), e))?;
        let id = path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
            .to_string();
        entries.push(CorpusEntry {
            id,
            content: content.trim().to_string(),
            content_file: None,
            expected_subsystem: subsystem.clone(),
            inject_every,
            inject_count,
            start_at_tick: 0, // заполняется выше
        });
    }

    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn test_corpus_from_yaml_inline() {
        let dir = tempfile::tempdir().unwrap();
        let yaml = dir.path().join("corpus.yaml");
        std::fs::write(&yaml, r#"
ticks_total: 1000
snapshot_every: 100
texts:
  - id: test1
    content: "Математика прекрасна."
    expected_subsystem: mathematics
    inject_every: 100
    inject_count: 5
"#).unwrap();
        let corpus = Corpus::from_yaml(&yaml).unwrap();
        assert_eq!(corpus.texts.len(), 1);
        assert_eq!(corpus.texts[0].content, "Математика прекрасна.");
    }

    #[test]
    fn test_corpus_content_file() {
        let dir = tempfile::tempdir().unwrap();
        let txt = dir.path().join("math.txt");
        std::fs::write(&txt, "Интеграл — основа анализа.").unwrap();
        let yaml = dir.path().join("corpus.yaml");
        std::fs::write(&yaml, r#"
ticks_total: 1000
texts:
  - id: math
    content_file: math.txt
    inject_every: 100
    inject_count: 5
"#).unwrap();
        let corpus = Corpus::from_yaml(&yaml).unwrap();
        assert_eq!(corpus.texts[0].content, "Интеграл — основа анализа.");
    }

    #[test]
    fn test_corpus_texts_dir() {
        let dir = tempfile::tempdir().unwrap();
        let texts = dir.path().join("writing");
        std::fs::create_dir(&texts).unwrap();
        std::fs::write(texts.join("essay.txt"), "Стиль — это человек.").unwrap();
        std::fs::write(texts.join("narrative.txt"), "История начинается с конфликта.").unwrap();

        let yaml = dir.path().join("corpus.yaml");
        std::fs::write(&yaml, format!(r#"
ticks_total: 5000
inject_every_default: 100
inject_count_default: 20
texts_dir:
  - path: writing
    subsystem: writing
"#)).unwrap();
        let corpus = Corpus::from_yaml(&yaml).unwrap();
        assert_eq!(corpus.texts.len(), 2);
        assert!(corpus.texts.iter().all(|e| e.expected_subsystem.as_deref() == Some("writing")));
        assert_ne!(corpus.texts[0].start_at_tick, corpus.texts[1].start_at_tick);
    }

    #[test]
    fn test_injection_ticks() {
        let entry = CorpusEntry {
            id: "t".into(), content: "x".into(), content_file: None,
            expected_subsystem: None,
            inject_every: 100, inject_count: 3, start_at_tick: 500,
        };
        assert_eq!(entry.injection_ticks(), vec![500, 600, 700]);
    }
}
