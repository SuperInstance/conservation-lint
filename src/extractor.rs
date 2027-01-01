//! Source code extractor: parses Rust files for constants, test counts, and distribution patterns.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// A numerical constant extracted from source code.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Constant {
    pub name: String,
    pub value: f64,
    pub file: PathBuf,
    pub line: usize,
    pub is_integer: bool,
}

/// A test count assertion found in a comment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestCountAssertion {
    pub expected_count: usize,
    pub file: PathBuf,
    pub line: usize,
    pub raw_comment: String,
}

/// A probability distribution pattern found in code.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistributionPattern {
    pub file: PathBuf,
    pub line: usize,
    pub function_name: String,
    pub distribution_values: Vec<String>,
    pub appears_to_sum: Option<f64>,
}

/// All data extracted from a crate's source.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ExtractedData {
    pub constants: Vec<Constant>,
    pub test_count_assertions: Vec<TestCountAssertion>,
    pub test_function_count: usize,
    /// `#[test]` functions counted in each file.
    #[serde(default)]
    pub test_functions_by_file: HashMap<PathBuf, usize>,
    /// Paths that could not be read, so were not checked.
    #[serde(default)]
    pub unreadable: Vec<PathBuf>,
    pub distribution_patterns: Vec<DistributionPattern>,
    pub files_scanned: usize,
}

/// Extracts conservation-relevant data from Rust source files.
pub struct SourceExtractor {
    const_re: Regex,
    test_fn_re: Regex,
    test_count_comment_re: Regex,
}

impl Default for SourceExtractor {
    fn default() -> Self {
        Self::new()
    }
}

impl SourceExtractor {
    pub fn new() -> Self {
        Self {
            // Match const and static declarations with numeric values
            const_re: Regex::new(
                r"(?m)^[ \t]*(?:pub(?:\([^)]*\))?\s+)?(?:const|static)\s+(\w+)\s*:\s*\w+\s*=\s*(-?\d+(?:_\d+)*(?:\.\d+(?:_\d+)*)?)\s*;",
            )
            .unwrap(),
            // Match #[test] function declarations
            test_fn_re: Regex::new(r"(?m)^\s*#\[(?:\w+::)*test\b").unwrap(),
            // Match test count assertions in comments: "// N tests" or "// N test cases"
            test_count_comment_re: Regex::new(
                r"//\s*(\d+)\s+tests?"
            ).unwrap(),
        }
    }

    /// Extract all data from a crate directory.
    pub fn extract_crate(&self, crate_dir: &Path) -> ExtractedData {
        let mut data = ExtractedData::default();
        let src_dir = crate_dir.join("src");

        if !src_dir.exists() {
            return data;
        }

        for entry in WalkDir::new(&src_dir) {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    let path = e.path().unwrap_or(&src_dir).to_path_buf();
                    data.unreadable.push(path);
                    continue;
                }
            };
            if entry.path().extension().is_none_or(|ext| ext != "rs") || entry.file_type().is_dir()
            {
                continue;
            }
            let path = entry.path().to_path_buf();
            match std::fs::read_to_string(&path) {
                Ok(content) => {
                    data.files_scanned += 1;
                    self.extract_from_file(&content, &path, &mut data);
                }
                Err(_) => data.unreadable.push(path),
            }
        }

        data
    }

    fn extract_from_file(&self, content: &str, path: &Path, data: &mut ExtractedData) {
        // Extract constants
        for caps in self.const_re.captures_iter(content) {
            let name = caps[1].to_string();
            let value_str = caps[2].replace('_', "");
            if let Ok(value) = value_str.parse::<f64>() {
                let line = line_of(content, caps.get(1).map_or(0, |m| m.start()));
                data.constants.push(Constant {
                    name,
                    value,
                    file: path.to_path_buf(),
                    line,
                    is_integer: !value_str.contains('.'),
                });
            }
        }

        // Count test functions
        let tests = self.test_fn_re.find_iter(content).count();
        data.test_function_count += tests;
        data.test_functions_by_file
            .insert(path.to_path_buf(), tests);

        // Extract test count assertions from comments
        for caps in self.test_count_comment_re.captures_iter(content) {
            if let Ok(count) = caps[1].parse::<usize>() {
                let line = line_of(content, caps.get(1).map_or(0, |m| m.start()));
                data.test_count_assertions.push(TestCountAssertion {
                    expected_count: count,
                    file: path.to_path_buf(),
                    line,
                    raw_comment: caps[0].to_string(),
                });
            }
        }

        // Extract distribution patterns
        self.extract_distributions(content, path, data);
    }

    fn extract_distributions(&self, content: &str, path: &Path, data: &mut ExtractedData) {
        // Look for arrays/vecs of floats that sum near 1.0 (probability distributions)
        let array_re = Regex::new(r"(?:vec!|&)\s*\[\s*([\d.]+(?:\s*,\s*[\d.]+)+)\s*\]").unwrap();

        for (line_num, line) in content.lines().enumerate() {
            for caps in array_re.captures_iter(line) {
                let values_str = &caps[1];
                let values: Vec<&str> = values_str.split(',').map(|s| s.trim()).collect();
                let parsed: Vec<f64> = values
                    .iter()
                    .filter_map(|v| v.parse::<f64>().ok())
                    .collect();

                let func_name = self.find_function_name(content, line_num);
                // Only arrays that are named like a distribution, and hold
                // decimals, are read as one.
                let context =
                    format!("{} {}", line, func_name.as_deref().unwrap_or("")).to_lowercase();
                let named = ["prob", "dist", "weight"]
                    .iter()
                    .any(|k| context.contains(k));
                if named
                    && values_str.contains('.')
                    && parsed.len() == values.len()
                    && parsed.iter().all(|&v| (0.0..=1.0).contains(&v))
                {
                    let sum: f64 = parsed.iter().sum();
                    if sum > 0.0 && sum < 2.0 {
                        // Find the enclosing function name
                        data.distribution_patterns.push(DistributionPattern {
                            file: path.to_path_buf(),
                            line: line_num + 1,
                            function_name: func_name.unwrap_or_else(|| "unknown".to_string()),
                            distribution_values: values.iter().map(|s| s.to_string()).collect(),
                            appears_to_sum: Some(sum),
                        });
                    }
                }
            }
        }
    }

    fn find_function_name(&self, content: &str, line_index: usize) -> Option<String> {
        let re = Regex::new(r"fn\s+(\w+)").ok()?;
        let lines: Vec<&str> = content.lines().take(line_index + 1).collect();
        for line in lines.iter().rev() {
            if let Some(caps) = re.captures(line) {
                return Some(caps[1].to_string());
            }
        }
        None
    }
}

/// Groups constants by their base name (stripping TOTAL/SUM/WEIGHT suffixes)
/// to identify sub-component relationships.
pub fn group_constants_by_base(constants: &[Constant]) -> HashMap<String, Vec<&Constant>> {
    let mut groups: HashMap<String, Vec<&Constant>> = HashMap::new();

    for constant in constants {
        let name = constant.name.to_uppercase();

        // Determine the base group
        let base = if name.contains("TOTAL") || name.contains("SUM") || name.contains("WEIGHT") {
            // Extract base: e.g., "SCORE_TOTAL" -> "SCORE", "TOTAL_WEIGHT" -> "WEIGHT"
            name.replace("TOTAL", "")
                .replace("SUM", "")
                .replace("WEIGHT", "")
                .replace("_", "")
                .trim()
                .to_string()
        } else {
            // Check if this looks like a sub-component (has a category prefix)
            name.split('_').next().unwrap_or(&name).to_string()
        };

        groups.entry(base).or_default().push(constant);
    }

    groups
}

/// One-based line number of a byte offset.
fn line_of(content: &str, pos: usize) -> usize {
    content[..pos].matches('\n').count() + 1
}
