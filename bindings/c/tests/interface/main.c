/* Runs the shared interface cases of the engine through the public C interface.
 *
 *   interface_cases <interface folder> <case-exceptions.tsv> [case id...]
 *
 * Every case file under <interface folder>/cases is read. The runner fails on a call
 * without an adapter, on a value, an error kind or a field that differs, on an
 * exception that is no longer needed, and when there are no cases. With case ids it
 * runs only those and prints the results. */
#define _POSIX_C_SOURCE 200809L
#if defined(__APPLE__)
#define _DARWIN_C_SOURCE
#endif

#include <dirent.h>
#include <sys/stat.h>

#include "case.h"
#include "adapters.h"

typedef struct {
    char *id;
    char *what;
    bool used;
    size_t line;
} Exception;

static Exception exceptions[1024];
static size_t exception_count;
static size_t failures;

static char *read_text(const char *name, size_t *length) {
    FILE *file = fopen(name, "rb");
    if (file == NULL) {
        json_die("cannot open %s", name);
    }
    if (fseek(file, 0, SEEK_END) != 0) {
        json_die("cannot read %s", name);
    }
    long size = ftell(file);
    if (size < 0 || fseek(file, 0, SEEK_SET) != 0) {
        json_die("cannot read %s", name);
    }
    char *text = json_alloc((size_t)size + 1);
    *length = fread(text, 1, (size_t)size, file);
    if (*length != (size_t)size) {
        json_die("cannot read %s", name);
    }
    fclose(file);
    return text;
}

/* case, what, reason: `what` is the name of a value, `error` or `call`. */
static void read_exceptions(const char *name) {
    size_t length = 0;
    char *text = read_text(name, &length);
    size_t number = 0;
    bool header = false;
    for (char *line = text; line < text + length;) {
        char *end = strchr(line, '\n');
        char *next = end != NULL ? end + 1 : text + length;
        if (end != NULL) {
            *end = 0;
        }
        number++;
        if (*line != 0 && *line != '#') {
            char *what = strchr(line, '\t');
            char *reason = what != NULL ? strchr(what + 1, '\t') : NULL;
            if (reason == NULL || reason[1] == 0 || strchr(reason + 1, '\t') != NULL) {
                json_die("%s:%zu: three cells, each with text", name, number);
            }
            *what++ = 0;
            *reason++ = 0;
            if (!header) {
                if (strcmp(line, "case") != 0 || strcmp(what, "what") != 0 ||
                    strcmp(reason, "reason") != 0) {
                    json_die("%s:%zu: the columns are case, what, reason", name, number);
                }
                header = true;
            } else {
                if (exception_count == sizeof exceptions / sizeof exceptions[0]) {
                    json_die("%s: too many exceptions", name);
                }
                for (size_t i = 0; i < exception_count; i++) {
                    if (strcmp(exceptions[i].id, line) == 0 &&
                        strcmp(exceptions[i].what, what) == 0) {
                        json_die("%s:%zu: an exception twice", name, number);
                    }
                }
                exceptions[exception_count++] = (Exception){line, what, false, number};
            }
        }
        line = next;
    }
    if (!header) {
        json_die("%s: no header line", name);
    }
}

/* A difference: a failure, unless it is listed as an exception. */
static bool differs(const Case *self, const char *what) {
    for (size_t i = 0; i < exception_count; i++) {
        if (strcmp(exceptions[i].id, self->id) == 0 && strcmp(exceptions[i].what, what) == 0) {
            exceptions[i].used = true;
            return false;
        }
    }
    failures++;
    printf("FAILED %s: %s", self->id, what);
    return true;
}

static void compare(const Case *self, const Json *expect) {
    if (self->unsupported != NULL) {
        if (differs(self, "call")) {
            printf(": the C interface has no %s\n", self->unsupported);
        }
        return;
    }
    const Json *error = json_get(expect, "error");
    if (error != NULL) {
        const Json *kind = json_get(error, "kind");
        const Json *field = json_get(error, "field");
        bool same = self->error_kind != NULL && kind != NULL && kind->kind == J_STRING &&
                    strcmp(self->error_kind, kind->text) == 0;
        if (!same) {
            if (differs(self, "error")) {
                printf(": expected ");
                json_print(stdout, kind);
                printf(", got %s (%s)\n", self->error_kind != NULL ? self->error_kind : "a result",
                       self->error_message != NULL ? self->error_message : "");
            }
            return;
        }
        if (field != NULL && field->kind == J_STRING &&
            (self->error_field == NULL || strcmp(self->error_field, field->text) != 0) &&
            differs(self, "field")) {
            printf(": expected %s, got %s (%s)\n", field->text,
                   self->error_field != NULL ? self->error_field : "none", self->error_message);
        }
        return;
    }
    const Json *values = json_get(expect, "values");
    if (values == NULL || values->kind != J_OBJECT || values->count == 0) {
        json_die("%s: expect needs values or an error", self->id);
    }
    if (self->error_kind != NULL) {
        if (differs(self, "error")) {
            printf(": expected values, got %s (%s)\n", self->error_kind, self->error_message);
        }
        return;
    }
    for (const Json *value = values->first; value != NULL; value = value->next) {
        const Json *actual = json_get(self->values, value->key);
        if (!json_matches(value, actual) && differs(self, value->key)) {
            printf(": expected ");
            json_print(stdout, value);
            printf(", got ");
            json_print(stdout, actual);
            printf("\n");
        }
    }
}

static const Json *member(const char *file, const Json *root, const char *name, JsonKind kind) {
    const Json *value = json_get(root, name);
    if (value == NULL || value->kind != kind) {
        json_die("%s: no %s", file, name);
    }
    return value;
}

/* The first name in a value that is not in a list of names with spaces between, or NULL. */
static const char *unknown_name(const Json *value, const char *names) {
    for (const Json *child = value->first; child != NULL; child = child->next) {
        size_t length = child->key != NULL ? strlen(child->key) : 0;
        bool known = child->key == NULL;
        for (const char *at = names; !known && (at = strstr(at, child->key)) != NULL; at++) {
            known = length > 0 && (at == names || at[-1] == ' ') &&
                    (at[length] == ' ' || at[length] == 0);
        }
        const char *unknown = known ? unknown_name(child, names) : child->key;
        if (unknown != NULL) {
            return unknown;
        }
    }
    return NULL;
}

static Case run_case(const char *folder, const char *file, const Json **expect) {
    size_t length = 0;
    char *text = read_text(file, &length);
    Json *root = json_parse(file, text, length);
    int64_t format = 0;
    if (!json_integer(json_get(root, "format"), &format) || format != 1) {
        json_die("%s: not of format 1", file);
    }
    const Json *options = json_get(root, "options");
    Case self = {
        .folder = folder,
        .id = member(file, root, "id", J_STRING)->text,
        .input = member(file, root, "input", J_OBJECT),
        .options = options != NULL ? options : json_new(J_OBJECT),
        .values = json_new(J_OBJECT),
    };
    *expect = member(file, root, "expect", J_OBJECT);
    const char *call = member(file, root, "call", J_STRING)->text;
    for (size_t i = 0; i < sizeof adapters / sizeof adapters[0]; i++) {
        if (strcmp(adapters[i].call, call) == 0) {
            const char *unknown = unknown_name(self.input, adapters[i].input);
            unknown = unknown != NULL ? unknown : unknown_name(self.options, adapters[i].options);
            if (unknown != NULL) {
                json_die("%s: %s has no %s", file, call, unknown);
            }
            adapters[i].run(&self);
            const char *unread = json_unread(self.input);
            unread = unread != NULL ? unread : json_unread(self.options);
            if (unread != NULL && self.unsupported == NULL && !self.refused_before) {
                json_die("%s: the adapter of %s does not read %s", file, call, unread);
            }
            return self;
        }
    }
    case_unsupported(&self, call);
    return self;
}

static char **files;
static size_t file_count;

static void find_files(const char *folder) {
    DIR *directory = opendir(folder);
    if (directory == NULL) {
        json_die("cannot open the folder %s", folder);
    }
    for (struct dirent *entry; (entry = readdir(directory)) != NULL;) {
        if (entry->d_name[0] == '.') {
            continue;
        }
        size_t size = strlen(folder) + strlen(entry->d_name) + 2;
        char *name = json_alloc(size);
        snprintf(name, size, "%s/%s", folder, entry->d_name);
        struct stat status;
        if (stat(name, &status) != 0) {
            json_die("cannot read %s", name);
        }
        size_t length = strlen(name);
        if (S_ISDIR(status.st_mode)) {
            find_files(name);
        } else if (length > 5 && strcmp(name + length - 5, ".json") == 0) {
            files = realloc(files, (file_count + 1) * sizeof *files);
            if (files == NULL) {
                json_die("out of memory");
            }
            files[file_count++] = name;
        }
    }
    closedir(directory);
}

static int by_name(const void *a, const void *b) {
    return strcmp(*(char *const *)a, *(char *const *)b);
}

int main(int argc, char **argv) {
    if (argc < 3) {
        json_die("usage: %s <interface folder> <case-exceptions.tsv> [case id...]", argv[0]);
    }
    size_t length = strlen(argv[1]) + 7;
    char *cases = json_alloc(length);
    snprintf(cases, length, "%s/cases", argv[1]);
    find_files(cases);
    if (file_count == 0) {
        json_die("no cases in %s", cases);
    }
    qsort(files, file_count, sizeof *files, by_name);
    read_exceptions(argv[2]);

    size_t ran = 0;
    char **ids = json_alloc(file_count * sizeof *ids);
    for (size_t i = 0; i < file_count; i++) {
        const Json *expect = NULL;
        Case self = run_case(argv[1], files[i], &expect);
        for (size_t k = 0; k < i; k++) {
            if (strcmp(ids[k], self.id) == 0) {
                json_die("%s: the id %s twice", files[i], self.id);
            }
        }
        ids[i] = json_copy(self.id, strlen(self.id));
        if (argc > 3) {
            bool wanted = false;
            for (int k = 3; k < argc; k++) {
                wanted = wanted || strcmp(argv[k], self.id) == 0;
            }
            if (!wanted) {
                continue;
            }
            printf("%s: %s %s ", self.id, self.error_kind != NULL ? self.error_kind : "values",
                   self.error_message != NULL ? self.error_message : "");
            json_print(stdout, self.values);
            printf("\n");
        }
        compare(&self, expect);
        ran++;
    }
    if (ran == 0) {
        json_die("no case with such an id");
    }
    size_t excepted = 0;
    for (size_t i = 0; i < exception_count; i++) {
        if (exceptions[i].used) {
            excepted++;
        } else if (argc == 3) {
            failures++;
            printf("FAILED %s:%zu: the exception %s of %s is not needed\n", argv[2],
                   exceptions[i].line, exceptions[i].what, exceptions[i].id);
        }
    }
    printf("%zu interface cases run, %zu exceptions, %zu failures\n", ran, excepted, failures);
    return failures == 0 ? 0 : 1;
}
