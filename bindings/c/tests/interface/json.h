/* A small JSON reader and value tree for the shared interface cases.
 *
 * Numbers keep their text: a case states inputs as shortest round-trip decimals,
 * which strtod reads back to the same double. Values that a call returned are put
 * into the same tree and compared with the expected ones, bit for bit. Every
 * allocation lives until the program ends; the cases are few and small. */
#ifndef SIDEREON_INTERFACE_JSON_H
#define SIDEREON_INTERFACE_JSON_H

#include <errno.h>
#include <inttypes.h>
#include <math.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef enum { J_NULL, J_BOOL, J_NUMBER, J_F64, J_STRING, J_ARRAY, J_OBJECT } JsonKind;

typedef struct Json Json;
struct Json {
    JsonKind kind;
    bool boolean;
    double f64;     /* J_F64 */
    char *text;     /* J_STRING, and J_NUMBER as written */
    char *key;      /* name in the parent object */
    Json *first;    /* children of J_ARRAY and J_OBJECT */
    Json *last;
    Json *next;
    size_t count;
    bool read;      /* found by json_get */
};

static void json_die(const char *format, ...) {
    va_list args;
    va_start(args, format);
    vfprintf(stderr, format, args);
    va_end(args);
    fputc('\n', stderr);
    exit(2);
}

static void *json_alloc(size_t size) {
    void *memory = calloc(1, size ? size : 1);
    if (memory == NULL) {
        json_die("out of memory");
    }
    return memory;
}

static char *json_copy(const char *text, size_t length) {
    char *copy = json_alloc(length + 1);
    memcpy(copy, text, length);
    return copy;
}

static Json *json_new(JsonKind kind) {
    Json *value = json_alloc(sizeof *value);
    value->kind = kind;
    return value;
}

static Json *json_append(Json *parent, const char *key, Json *child) {
    if (key != NULL) {
        child->key = json_copy(key, strlen(key));
    }
    if (parent->last != NULL) {
        parent->last->next = child;
    } else {
        parent->first = child;
    }
    parent->last = child;
    parent->count++;
    return child;
}

static Json *json_get(const Json *object, const char *key) {
    if (object == NULL || object->kind != J_OBJECT) {
        return NULL;
    }
    for (Json *child = object->first; child != NULL; child = child->next) {
        if (strcmp(child->key, key) == 0) {
            child->read = true;
            return child;
        }
    }
    return NULL;
}

/* The first name in a value that nobody asked for, or NULL. */
static const char *json_unread(const Json *value) {
    for (const Json *child = value->first; child != NULL; child = child->next) {
        if (child->key != NULL && !child->read) {
            return child->key;
        }
        const char *inner = json_unread(child);
        if (inner != NULL) {
            return inner;
        }
    }
    return NULL;
}

/* ---- reading ---- */

typedef struct {
    const char *name;
    const char *at;
    const char *end;
    int depth;
} JsonReader;

static void json_syntax(const JsonReader *reader, const char *what) {
    json_die("%s: %s near \"%.20s\"", reader->name, what, reader->at);
}

static void json_space(JsonReader *reader) {
    while (reader->at < reader->end && strchr(" \t\r\n", *reader->at) != NULL) {
        reader->at++;
    }
}

static bool json_take(JsonReader *reader, char wanted) {
    json_space(reader);
    if (reader->at < reader->end && *reader->at == wanted) {
        reader->at++;
        return true;
    }
    return false;
}

static unsigned json_hex4(JsonReader *reader) {
    unsigned code = 0;
    for (int i = 0; i < 4; i++) {
        char c = reader->at < reader->end ? *reader->at++ : 0;
        unsigned digit = 0;
        if (c >= '0' && c <= '9') {
            digit = (unsigned)(c - '0');
        } else if (c >= 'a' && c <= 'f') {
            digit = (unsigned)(c - 'a') + 10;
        } else if (c >= 'A' && c <= 'F') {
            digit = (unsigned)(c - 'A') + 10;
        } else {
            json_syntax(reader, "bad \\u escape");
        }
        code = code * 16 + digit;
    }
    return code;
}

static char *json_utf8(char *out, unsigned code) {
    if (code < 0x80) {
        *out++ = (char)code;
    } else if (code < 0x800) {
        *out++ = (char)(0xC0 | (code >> 6));
        *out++ = (char)(0x80 | (code & 63));
    } else if (code < 0x10000) {
        *out++ = (char)(0xE0 | (code >> 12));
        *out++ = (char)(0x80 | ((code >> 6) & 63));
        *out++ = (char)(0x80 | (code & 63));
    } else {
        *out++ = (char)(0xF0 | (code >> 18));
        *out++ = (char)(0x80 | ((code >> 12) & 63));
        *out++ = (char)(0x80 | ((code >> 6) & 63));
        *out++ = (char)(0x80 | (code & 63));
    }
    return out;
}

static char *json_read_string(JsonReader *reader) {
    char *text = json_alloc((size_t)(reader->end - reader->at) + 1);
    char *out = text;
    for (;;) {
        if (reader->at >= reader->end || (unsigned char)*reader->at < 0x20) {
            json_syntax(reader, "unfinished string");
        }
        char c = *reader->at++;
        if (c == '"') {
            break;
        }
        if (c != '\\') {
            *out++ = c;
            continue;
        }
        c = reader->at < reader->end ? *reader->at++ : 0;
        const char *from = "\"\\/bfnrt";
        const char *to = "\"\\/\b\f\n\r\t";
        const char *found = c != 0 ? strchr(from, c) : NULL;
        if (found != NULL) {
            *out++ = to[found - from];
        } else if (c == 'u') {
            unsigned code = json_hex4(reader);
            if (code >= 0xD800 && code < 0xDC00) {
                if (reader->end - reader->at < 6 || reader->at[0] != '\\' || reader->at[1] != 'u') {
                    json_syntax(reader, "half a surrogate pair");
                }
                reader->at += 2;
                unsigned low = json_hex4(reader);
                if (low < 0xDC00 || low > 0xDFFF) {
                    json_syntax(reader, "half a surrogate pair");
                }
                code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
            }
            if (code == 0) {
                json_syntax(reader, "a NUL in a string");
            }
            out = json_utf8(out, code);
        } else {
            json_syntax(reader, "bad escape");
        }
    }
    return text;
}

static Json *json_read_value(JsonReader *reader) {
    json_space(reader);
    if (reader->at >= reader->end || ++reader->depth > 64) {
        json_syntax(reader, "no value or too deep");
    }
    Json *value = NULL;
    size_t left = (size_t)(reader->end - reader->at);
    if (json_take(reader, '{')) {
        value = json_new(J_OBJECT);
        if (!json_take(reader, '}')) {
            do {
                if (!json_take(reader, '"')) {
                    json_syntax(reader, "expected a name");
                }
                char *key = json_read_string(reader);
                if (json_get(value, key) != NULL) {
                    json_syntax(reader, "a name twice");
                }
                if (!json_take(reader, ':')) {
                    json_syntax(reader, "expected a colon");
                }
                json_append(value, key, json_read_value(reader));
            } while (json_take(reader, ','));
            if (!json_take(reader, '}')) {
                json_syntax(reader, "unfinished object");
            }
        }
    } else if (json_take(reader, '[')) {
        value = json_new(J_ARRAY);
        if (!json_take(reader, ']')) {
            do {
                json_append(value, NULL, json_read_value(reader));
            } while (json_take(reader, ','));
            if (!json_take(reader, ']')) {
                json_syntax(reader, "unfinished array");
            }
        }
    } else if (json_take(reader, '"')) {
        value = json_new(J_STRING);
        value->text = json_read_string(reader);
    } else if (left >= 4 && memcmp(reader->at, "null", 4) == 0) {
        value = json_new(J_NULL);
        reader->at += 4;
    } else if (left >= 4 && memcmp(reader->at, "true", 4) == 0) {
        value = json_new(J_BOOL);
        value->boolean = true;
        reader->at += 4;
    } else if (left >= 5 && memcmp(reader->at, "false", 5) == 0) {
        value = json_new(J_BOOL);
        reader->at += 5;
    } else {
        const char *start = reader->at;
        while (reader->at < reader->end && strchr("+-.eE0123456789", *reader->at) != NULL) {
            reader->at++;
        }
        value = json_new(J_NUMBER);
        value->text = json_copy(start, (size_t)(reader->at - start));
        char *end = NULL;
        (void)strtod(value->text, &end);
        if (reader->at == start || *end != 0 || *start == '+' || *start == '.') {
            json_syntax(reader, "bad value");
        }
    }
    reader->depth--;
    return value;
}

static Json *json_parse(const char *name, const char *text, size_t length) {
    JsonReader reader = {name, text, text + length, 0};
    Json *value = json_read_value(&reader);
    json_space(&reader);
    if (reader.at != reader.end) {
        json_syntax(&reader, "text after the value");
    }
    return value;
}

/* ---- typed access ---- */

static bool json_f64_text(const char *text, double *out) {
    if (strncmp(text, "f64:", 4) != 0 || strlen(text) != 20 ||
        strspn(text + 4, "0123456789abcdef") != 16) {
        return false;
    }
    uint64_t bits = strtoull(text + 4, NULL, 16);
    memcpy(out, &bits, sizeof bits);
    return true;
}

/* A double: a decimal, or a string with its bits. */
static bool json_double(const Json *value, double *out) {
    if (value == NULL) {
        return false;
    }
    if (value->kind == J_STRING) {
        return json_f64_text(value->text, out);
    }
    if (value->kind != J_NUMBER) {
        return false;
    }
    *out = strtod(value->text, NULL);
    return true;
}

static bool json_integer(const Json *value, int64_t *out) {
    if (value == NULL || value->kind != J_NUMBER || strpbrk(value->text, ".eE") != NULL) {
        return false;
    }
    char *end = NULL;
    errno = 0;
    long long number = strtoll(value->text, &end, 10);
    if (errno != 0 || *end != 0) {
        return false;
    }
    *out = number;
    return true;
}

/* ---- results ---- */

static Json *json_of_f64(double number) {
    Json *value = json_new(J_F64);
    value->f64 = number;
    return value;
}

static Json *json_of_integer(int64_t number) {
    char text[32];
    snprintf(text, sizeof text, "%" PRId64, number);
    Json *value = json_new(J_NUMBER);
    value->text = json_copy(text, strlen(text));
    return value;
}

static Json *json_of_bool(bool boolean) {
    Json *value = json_new(J_BOOL);
    value->boolean = boolean;
    return value;
}

static Json *json_of_text(const char *text) {
    Json *value = json_new(J_STRING);
    value->text = json_copy(text, strlen(text));
    return value;
}

static Json *json_of_f64s(const double *numbers, size_t count) {
    Json *value = json_new(J_ARRAY);
    for (size_t i = 0; i < count; i++) {
        json_append(value, NULL, json_of_f64(numbers[i]));
    }
    return value;
}

/* Whether a result is the expected value. A double is expected as its bits, and an
 * object may hold more names than the case expects. */
static bool json_matches(const Json *expected, const Json *actual) {
    if (actual == NULL) {
        return false;
    }
    if (actual->kind == J_F64) {
        double wanted = 0.0;
        return expected->kind == J_STRING && json_f64_text(expected->text, &wanted) &&
               memcmp(&wanted, &actual->f64, sizeof wanted) == 0;
    }
    if (expected->kind != actual->kind) {
        return false;
    }
    switch (expected->kind) {
    case J_NULL:
        return true;
    case J_BOOL:
        return expected->boolean == actual->boolean;
    case J_NUMBER:
    case J_STRING:
        return strcmp(expected->text, actual->text) == 0;
    case J_ARRAY: {
        if (expected->count != actual->count) {
            return false;
        }
        const Json *b = actual->first;
        for (const Json *a = expected->first; a != NULL; a = a->next, b = b->next) {
            if (!json_matches(a, b)) {
                return false;
            }
        }
        return true;
    }
    case J_OBJECT:
        for (const Json *a = expected->first; a != NULL; a = a->next) {
            if (!json_matches(a, json_get(actual, a->key))) {
                return false;
            }
        }
        return true;
    default:
        return false;
    }
}

static void json_print(FILE *out, const Json *value) {
    if (value == NULL) {
        fputs("(not returned)", out);
        return;
    }
    uint64_t bits = 0;
    double number = 0.0;
    switch (value->kind) {
    case J_NULL:
        fputs("null", out);
        break;
    case J_BOOL:
        fputs(value->boolean ? "true" : "false", out);
        break;
    case J_F64:
        memcpy(&bits, &value->f64, sizeof bits);
        fprintf(out, "f64:%016" PRIx64 " (%.17g)", bits, value->f64);
        break;
    case J_NUMBER:
        fputs(value->text, out);
        break;
    case J_STRING:
        fprintf(out, "\"%s\"", value->text);
        if (json_f64_text(value->text, &number)) {
            fprintf(out, " (%.17g)", number);
        }
        break;
    default:
        fputc(value->kind == J_ARRAY ? '[' : '{', out);
        for (const Json *child = value->first; child != NULL; child = child->next) {
            if (child->key != NULL) {
                fprintf(out, "%s: ", child->key);
            }
            json_print(out, child);
            if (child->next != NULL) {
                fputs(", ", out);
            }
        }
        fputc(value->kind == J_ARRAY ? ']' : '}', out);
    }
}

#endif
