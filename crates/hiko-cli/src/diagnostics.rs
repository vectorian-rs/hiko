use codespan_reporting::diagnostic::{Diagnostic, Label, Severity};
use codespan_reporting::files::SimpleFiles;
use codespan_reporting::term;
use codespan_reporting::term::termcolor::{ColorChoice, StandardStream};
use hiko_syntax::span::Span;

pub(super) struct DiagCtx {
    pub(super) files: SimpleFiles<String, String>,
    pub(super) file_id: usize,
}

impl DiagCtx {
    pub(super) fn new(name: &str, source: String) -> Self {
        let mut files = SimpleFiles::new();
        let file_id = files.add(name.to_string(), source);
        Self { files, file_id }
    }

    /// Only call after resolving bytecode provenance to the entry file.
    pub(super) fn entry_span(&self, span: Span) -> Option<Span> {
        if span.file_id as usize != self.file_id || span.start >= span.end {
            return None;
        }
        self.files
            .get(self.file_id)
            .ok()?
            .source()
            .get(span.start as usize..span.end as usize)?;
        Some(span)
    }

    fn emit(&self, severity: Severity, message: &str, span: Option<Span>) {
        let writer = StandardStream::stderr(ColorChoice::Auto);
        let config = term::Config::default();
        let diag = if let Some(span) = span {
            Diagnostic::new(severity)
                .with_message(message)
                .with_labels(vec![Label::primary(
                    self.file_id,
                    span.start as usize..span.end as usize,
                )])
        } else {
            Diagnostic::new(severity).with_message(message)
        };
        term::emit(&mut writer.lock(), &config, &self.files, &diag).ok();
    }

    pub(super) fn error(&self, message: &str, span: Option<Span>) {
        self.emit(Severity::Error, message, span);
    }

    pub(super) fn warning(&self, message: &str, span: Option<Span>) {
        self.emit(Severity::Warning, message, span);
    }
}
