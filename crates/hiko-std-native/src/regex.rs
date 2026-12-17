use ::regex::{Regex, RegexBuilder};
use hiko_builtin_meta::RegexError;
use std::borrow::Cow;
use std::sync::{Arc, Mutex};

/// Patterns a process tree keeps compiled.
const REGEX_CACHE_ENTRIES: usize = 32;
/// Size limits for a cached regex's compiled program and lazy DFA. A
/// pattern over them is compiled with the default limits and not cached, so
/// the cache holds at most about `REGEX_CACHE_ENTRIES` x 512 KiB.
const CACHED_REGEX_SIZE_LIMIT: usize = 256 * 1024;
const CACHED_REGEX_DFA_SIZE_LIMIT: usize = 256 * 1024;

/// Compiled regexes shared by a process tree, most recently used first.
/// `regex_match` and `regex_replace` compile their pattern on every call
/// otherwise. Host work is charged as if the pattern were compiled, so the
/// cache changes the time a call takes, not what it costs.
#[derive(Debug, Default)]
pub struct RegexCache {
    // `Arc<Regex>`, not `Regex`: a cloned `Regex` gets its own search
    // cache, which it allocates again on its first search.
    entries: Mutex<Vec<(Arc<str>, Arc<Regex>)>>,
}

impl RegexCache {
    /// The compiled `pattern`, from the cache or compiled now.
    fn get(&self, pattern: &Arc<str>) -> Result<Arc<Regex>, ::regex::Error> {
        {
            let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(i) = entries.iter().position(|(p, _)| p == pattern) {
                let entry = entries.remove(i);
                let regex = entry.1.clone();
                entries.insert(0, entry);
                return Ok(regex);
            }
        }
        // Compile without the lock, so a slow pattern does not stall other
        // processes of the tree.
        let regex = match RegexBuilder::new(pattern)
            .size_limit(CACHED_REGEX_SIZE_LIMIT)
            .dfa_size_limit(CACHED_REGEX_DFA_SIZE_LIMIT)
            .build()
        {
            Ok(regex) => Arc::new(regex),
            Err(::regex::Error::CompiledTooBig(_)) => return Regex::new(pattern).map(Arc::new),
            Err(e) => return Err(e),
        };
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if !entries.iter().any(|(p, _)| p == pattern) {
            entries.insert(0, (pattern.clone(), regex.clone()));
            entries.truncate(REGEX_CACHE_ENTRIES);
        }
        Ok(regex)
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.lock().unwrap().len()
    }
}

// regex erases parser guard failures into Error::Syntax. Consult the
// typed parser only on that error path, never on a cache hit.
fn invalid_pattern(pattern: &str) -> bool {
    use regex_syntax::ast::ErrorKind::{CaptureLimitExceeded, NestLimitExceeded};
    match regex_syntax::parse(pattern) {
        Err(regex_syntax::Error::Parse(e)) => {
            !matches!(e.kind(), NestLimitExceeded(_) | CaptureLimitExceeded)
        }
        Err(regex_syntax::Error::Translate(_)) => true,
        _ => false,
    }
}

impl RegexCache {
    fn compile(
        &self,
        pattern: &Arc<str>,
        name: &str,
    ) -> Result<Result<Arc<Regex>, RegexError>, String> {
        match self.get(pattern) {
            Ok(re) => Ok(Ok(re)),
            Err(::regex::Error::Syntax(_)) if invalid_pattern(pattern) => {
                Ok(Err(RegexError::InvalidPattern(None)))
            }
            Err(e) => Err(format!("{name}: {e}")),
        }
    }

    pub fn matches(
        &self,
        text: &str,
        pattern: &Arc<str>,
    ) -> Result<Result<bool, RegexError>, String> {
        Ok(self
            .compile(pattern, "regex_match")?
            .map(|re| re.is_match(text)))
    }

    pub fn replace<'a>(
        &self,
        text: &'a str,
        pattern: &Arc<str>,
        replacement: &str,
    ) -> Result<Result<Cow<'a, str>, RegexError>, String> {
        Ok(self
            .compile(pattern, "regex_replace")?
            .map(|re| re.replace_all(text, replacement)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regex_cache_reuses_a_pattern_and_stays_bounded() {
        let cache = RegexCache::default();
        let pattern: Arc<str> = Arc::from("^a+$");
        assert!(cache.get(&pattern).unwrap().is_match("aaa"));
        assert!(cache.get(&pattern).unwrap().is_match("a"));
        assert_eq!(cache.len(), 1);
        for i in 0..100 {
            let pattern: Arc<str> = Arc::from(format!("^x{i}$").as_str());
            assert!(cache.get(&pattern).unwrap().is_match(&format!("x{i}")));
        }
        assert_eq!(cache.len(), REGEX_CACHE_ENTRIES);
    }

    /// A pattern over the cache's size limits still compiles, with the
    /// default limits, and is not kept.
    #[test]
    fn regex_cache_does_not_keep_large_patterns() {
        let cache = RegexCache::default();
        let pattern: Arc<str> = Arc::from(r"\w{100}");
        assert!(cache.get(&pattern).is_ok());
        assert_eq!(cache.len(), 0);
    }
}
