/* One shared case as an adapter sees it, and what the adapter hands back.
 *
 * An adapter reads `input` and `options`, makes the call with the public header only,
 * and either returns values with case_value or reports a refusal with case_error. An
 * option that a case leaves out is left out of the C call too. main.c refuses a case
 * with a name that the call does not have, and one that its adapter did not read, so that
 * a new option cannot go unnoticed. */
#ifndef SIDEREON_INTERFACE_CASE_H
#define SIDEREON_INTERFACE_CASE_H

#include "json.h"

#include "sidereon.h"

typedef struct {
    const char *folder;  /* the interface folder of the engine */
    const char *id;
    const Json *input;
    const Json *options;
    Json *values;        /* results by name */
    char *error_kind;    /* a refusal: one of the kinds of CALLS.md */
    char *error_field;
    char *error_message;
    char *unsupported;   /* what the C interface cannot express */
    bool refused_before; /* refused before the call under test */
} Case;

typedef void (*Adapter)(Case *);

static inline void case_value(Case *self, const char *name, Json *value) {
    json_append(self->values, name, value);
}

/* The C interface has no way to state or return `what`. */
static inline void case_unsupported(Case *self, const char *what) {
    if (self->unsupported == NULL) {
        self->unsupported = json_copy(what, strlen(what));
    }
}

static inline void case_error(Case *self, const char *kind, const char *field) {
    char message[2048];
    size_t length = sidereon_last_error_message(message, sizeof message);
    if (length >= sizeof message) {
        length = sizeof message - 1;
    }
    self->error_kind = json_copy(kind, strlen(kind));
    self->error_field = field != NULL ? json_copy(field, strlen(field)) : NULL;
    self->error_message = json_copy(message, length);
}

/* An input that a case leaves out and the C call always takes: the adapter refuses it. */
static inline void case_missing(Case *self, const char *name) {
    if (self->error_kind == NULL) {
        case_error(self, "invalid_input", name);
        free(self->error_message);
        self->error_message = json_copy("not stated", strlen("not stated"));
        self->refused_before = true;
    }
}

/* A file or text input that cannot be read. C reads it with a function of its own, so the
 * call under test is not reached. */
static inline void case_unreadable(Case *self) {
    case_error(self, "parse", NULL);
    self->refused_before = true;
}

/* The bytes of a file input, {"file": "files/..."} or {"text": "..."}. */
static inline char *case_file(const Case *self, const Json *value, size_t *length) {
    const Json *text = json_get(value, "text");
    if (text != NULL && text->kind == J_STRING) {
        *length = strlen(text->text);
        return json_copy(text->text, *length);
    }
    const Json *path = json_get(value, "file");
    if (path == NULL || path->kind != J_STRING || strstr(path->text, "..") != NULL) {
        json_die("%s: a file input is {\"file\": \"files/...\"} or {\"text\": \"...\"}", self->id);
    }
    size_t size = strlen(self->folder) + strlen(path->text) + 2;
    char *name = json_alloc(size);
    snprintf(name, size, "%s/%s", self->folder, path->text);
    FILE *file = fopen(name, "rb");
    if (file == NULL) {
        json_die("%s: cannot open %s", self->id, name);
    }
    char *bytes = NULL;
    size_t capacity = 0;
    *length = 0;
    for (;;) {
        if (*length == capacity) {
            capacity = capacity == 0 ? 65536 : capacity * 2;
            bytes = realloc(bytes, capacity + 1);
            if (bytes == NULL) {
                json_die("out of memory");
            }
        }
        size_t got = fread(bytes + *length, 1, capacity - *length, file);
        if (got == 0) {
            break;
        }
        *length += got;
    }
    if (ferror(file)) {
        json_die("%s: cannot read %s", self->id, name);
    }
    fclose(file);
    bytes[*length] = 0;
    return bytes;
}

#endif
