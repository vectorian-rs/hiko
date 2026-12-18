#include "tree_sitter/parser.h"
#include <string.h>

// Tree-sitter 0.24's contextual lexer will accept keywords as identifiers
// when only an identifier is expected. Check restricted names here instead.
enum Token {
    RECORD_LABEL, HOLE_OPEN, TYPE_VARIABLE, BINDER, COMMENT_BODY,
    INTEGER, FLOAT, WORD, ERROR_SENTINEL,
};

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

static bool digit(int32_t c) { return c >= '0' && c <= '9'; }
static bool lower(int32_t c) { return c >= 'a' && c <= 'z'; }
static bool ident_continue(int32_t c) {
    return lower(c) || (c >= 'A' && c <= 'Z') || digit(c) || c == '_';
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

static bool scan_name(TSLexer *lexer, enum Token kind) {
    if (!lower(lexer->lookahead) && !(kind == BINDER && lexer->lookahead == '_')) return false;
    char text[sizeof("structure")];
    size_t size = 0;
    do {
        if (size < sizeof(text)) text[size++] = (char)lexer->lookahead;
        lexer->advance(lexer, false);
    } while (ident_continue(lexer->lookahead));
    if (size == 1 && text[0] == '_') return false; // wildcard
    if (size < sizeof(text)) {
        text[size] = '\0';
        for (size_t i = 0; i < sizeof(keywords) / sizeof(*keywords); i++) {
            if (strcmp(text, keywords[i]) == 0) return false;
        }
        if (kind == TYPE_VARIABLE) {
            for (size_t i = 0; i < sizeof(reserved_types) / sizeof(*reserved_types); i++) {
                if (strcmp(text, reserved_types[i]) == 0) return false;
            }
        }
    }
    return true;
}

static bool scan_comment(TSLexer *lexer) {
    lexer->advance(lexer, false); // (
    if (lexer->lookahead != '*') return false;
    lexer->advance(lexer, false);
    lexer->result_symbol = COMMENT_BODY;
    unsigned depth = 1;
    while (!lexer->eof(lexer)) {
        int32_t c = lexer->lookahead;
        if (depth == 1 && c == '*') lexer->mark_end(lexer);
        lexer->advance(lexer, false);
        if (c == '(' && lexer->lookahead == '*') {
            depth++;
            lexer->advance(lexer, false);
        } else if (c == '*' && lexer->lookahead == ')') {
            if (--depth == 0) return true; // grammar consumes the outer close
            lexer->advance(lexer, false);
        }
    }
    lexer->mark_end(lexer); // unterminated: the parser reports a missing close
    return true;
}

static bool scan_digits(TSLexer *lexer, bool hex) {
    bool found = false;
    for (;;) {
        int32_t c = lexer->lookahead;
        bool hex_letter = (c >= 'A' && c <= 'F') || (c >= 'a' && c <= 'f');
        if (!digit(c) && !(hex && hex_letter)) return found;
        found = true;
        lexer->advance(lexer, false);
    }
}

// Commit to a word or exponent prefix just as the compiler does. A regexp
// alone would let incomplete 0wx or 1e fall back to integer application.
static bool scan_number(TSLexer *lexer, const bool *valid) {
    bool zero = lexer->lookahead == '0';
    lexer->advance(lexer, false);
    if (zero && lexer->lookahead == 'w') {
        lexer->advance(lexer, false);
        bool hex = lexer->lookahead == 'x' || lexer->lookahead == 'X';
        if (hex) lexer->advance(lexer, false);
        lexer->result_symbol = WORD;
        return valid[WORD] && scan_digits(lexer, hex);
    }
    scan_digits(lexer, false);
    lexer->result_symbol = INTEGER;
    if (lexer->lookahead == '.') {
        lexer->mark_end(lexer);
        lexer->advance(lexer, false);
        if (!scan_digits(lexer, false)) return valid[INTEGER]; // projection or ..
        lexer->result_symbol = FLOAT;
    }
    if (lexer->lookahead == 'e' || lexer->lookahead == 'E') {
        lexer->advance(lexer, false);
        if (lexer->lookahead == '+' || lexer->lookahead == '-') lexer->advance(lexer, false);
        if (!scan_digits(lexer, false)) return false;
        lexer->result_symbol = FLOAT;
    }
    lexer->mark_end(lexer);
    return valid[lexer->result_symbol];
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
        if (!scan_name(lexer, HOLE_OPEN) || lexer->lookahead != '}') return false;
        lexer->result_symbol = HOLE_OPEN;
        return true;
    }
    while (lexer->lookahead == ' ' ||
           (lexer->lookahead >= '\t' && lexer->lookahead <= '\r')) {
        lexer->advance(lexer, true);
    }
    if (valid_symbols[COMMENT_BODY] && lexer->lookahead == '(') return scan_comment(lexer);
    if (valid_symbols[INTEGER] && digit(lexer->lookahead)) return scan_number(lexer, valid_symbols);
    enum Token kind;
    if (valid_symbols[BINDER]) kind = BINDER;
    else if (valid_symbols[TYPE_VARIABLE]) kind = TYPE_VARIABLE;
    else if (valid_symbols[RECORD_LABEL]) kind = RECORD_LABEL;
    else return false;
    if (!scan_name(lexer, kind)) return false;
    lexer->result_symbol = kind;
    return true;
}
