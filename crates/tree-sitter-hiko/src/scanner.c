#include "tree_sitter/parser.h"
#include <string.h>

// Tree-sitter 0.24's contextual lexer will accept keywords as identifiers
// when only an identifier is expected. Labels, template holes and type
// variables forbid that fallback.
enum Token { RECORD_LABEL, HOLE_OPEN, TYPE_VARIABLE, ERROR_SENTINEL };

static const char *const keywords[] = {
    "val", "fun", "fn", "let", "in", "end", "if", "then", "else", "case",
    "of", "datatype", "type", "local", "and", "rec", "import", "use",
    "signature", "sig", "structure", "struct", "true", "false", "not",
    "andalso", "orelse", "mod", "as", "effect", "handle", "with", "perform",
    "resume", "return",
};

// The Rust parser/editor parity test exercises every RESERVED_LOWERCASE_TYPES entry.
static const char *const reserved_types[] = {
    "int", "float", "word", "bool", "string", "char", "unit", "bytes", "rng",
    "list", "pid", "option", "result", "natural", "positive",
};

static bool lower(int32_t c) { return c >= 'a' && c <= 'z'; }
static bool ident_continue(int32_t c) {
    return lower(c) || (c >= 'A' && c <= 'Z') ||
           (c >= '0' && c <= '9') || c == '_';
}

void *tree_sitter_hiko_external_scanner_create(void) { return NULL; }
void tree_sitter_hiko_external_scanner_destroy(void *payload) { (void)payload; }
unsigned tree_sitter_hiko_external_scanner_serialize(void *payload, char *buffer) {
    (void)payload;
    (void)buffer;
    return 0;
}
void tree_sitter_hiko_external_scanner_deserialize(void *payload, const char *buffer,
                                                   unsigned length) {
    (void)payload;
    (void)buffer;
    (void)length;
}

// A lowercase name that is not a keyword; leaves the lexer after it.
static bool scan_name(TSLexer *lexer, bool type_variable) {
    if (!lower(lexer->lookahead)) return false;
    char text[sizeof("structure")];
    size_t size = 0;
    do {
        if (size < sizeof(text)) text[size++] = (char)lexer->lookahead;
        lexer->advance(lexer, false);
    } while (ident_continue(lexer->lookahead));
    if (size < sizeof(text)) {
        text[size] = '\0';
        for (size_t i = 0; i < sizeof(keywords) / sizeof(*keywords); i++) {
            if (strcmp(text, keywords[i]) == 0) return false;
        }
        if (type_variable) {
            for (size_t i = 0; i < sizeof(reserved_types) / sizeof(*reserved_types); i++) {
                if (strcmp(text, reserved_types[i]) == 0) return false;
            }
        }
    }
    return true;
}

bool tree_sitter_hiko_external_scanner_scan(void *payload, TSLexer *lexer,
                                          const bool *valid_symbols) {
    (void)payload;
    // Error recovery marks every symbol valid; a label must not swallow
    // the words that recovery skips.
    if (valid_symbols[ERROR_SENTINEL]) return false;
    if (valid_symbols[HOLE_OPEN]) {
        // In a template, `{` opens a hole only when a name and `}` follow
        // directly, as in the compiler lexer.
        if (lexer->lookahead != '{') return false;
        lexer->advance(lexer, false);
        lexer->mark_end(lexer);
        if (!scan_name(lexer, false) || lexer->lookahead != '}') return false;
        lexer->result_symbol = HOLE_OPEN;
        return true;
    }
    bool type_variable = valid_symbols[TYPE_VARIABLE];
    if (!valid_symbols[RECORD_LABEL] && !type_variable) return false;
    while (lexer->lookahead == ' ' ||
           (lexer->lookahead >= '\t' && lexer->lookahead <= '\r')) {
        lexer->advance(lexer, true);
    }
    if (!scan_name(lexer, type_variable)) return false;
    lexer->mark_end(lexer);
    lexer->result_symbol = type_variable ? TYPE_VARIABLE : RECORD_LABEL;
    return true;
}
