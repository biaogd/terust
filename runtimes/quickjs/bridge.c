#include <stdlib.h>
#include <string.h>
#include <sys/time.h>
#include "quickjs.h"

// Both languages must use the same linear-memory allocator.
extern void *reserve_bytes(size_t n);
extern void release_bytes(void *p, size_t n);
void *malloc(size_t n) {
    if (n > SIZE_MAX - 16) return NULL;
    size_t *base = reserve_bytes(n + 16);
    if (!base) return NULL;
    *base = n;
    return (char *)base + 16;
}
void free(void *p) {
    if (!p) return;
    size_t *base = (size_t *)((char *)p - 16);
    release_bytes(base, *base + 16);
}
void *calloc(size_t n, size_t width) {
    if (width && n > SIZE_MAX / width) return NULL;
    void *p = malloc(n * width);
    if (p) memset(p, 0, n * width);
    return p;
}
void *realloc(void *p, size_t n) {
    if (!p) return malloc(n);
    if (!n) { free(p); return NULL; }
    size_t old = *(size_t *)((char *)p - 16);
    void *q = malloc(n);
    if (!q) return NULL;
    memcpy(q, p, old < n ? old : n);
    free(p);
    return q;
}

// No clock import. Callers provide timestamps.
int gettimeofday(struct timeval *tv, void *tz) {
    *tv = (struct timeval){0};
    return 0;
}

static JSContext *ctx;
static JSValue app;
static const char *result;

// ABI 8 bundles exchange Postcard in ArrayBuffers. The older render import
// below stays independent so existing Rust + JS packages keep working.
static JSValue flush, frame;
static const char *error;

static uint64_t failed(void) {
    JSValue exception = JS_GetException(ctx);
    error = JS_ToCString(ctx, exception);
    JS_FreeValue(ctx, exception);
    return 0;
}

uint64_t last_error(void) {
    return error ? ((uint64_t)(uintptr_t)error << 32) | strlen(error) : 0;
}

int start_bundle(const char *code, size_t len, int check) {
    if (ctx) return 0;
    JSRuntime *rt = JS_NewRuntime();
    if (!rt) return 0;
    ctx = JS_NewContextRaw(rt);
    if (!ctx) return 0;
    JS_AddIntrinsicBaseObjects(ctx);
    JS_AddIntrinsicEval(ctx);
    JS_AddIntrinsicJSON(ctx);
    JS_AddIntrinsicRegExp(ctx);
    JS_AddIntrinsicProxy(ctx);
    JS_AddIntrinsicMapSet(ctx);
    JS_AddIntrinsicTypedArrays(ctx);
    JS_AddIntrinsicPromise(ctx);
    int flags = JS_EVAL_TYPE_GLOBAL | (check ? JS_EVAL_FLAG_COMPILE_ONLY : 0);
    JSValue evaluated = JS_Eval(ctx, code, len, "plugin.js", flags);
    if (JS_IsException(evaluated)) return failed();
    JS_FreeValue(ctx, evaluated);
    if (check) return 1;
    JSValue global = JS_GetGlobalObject(ctx);
    app = JS_GetPropertyStr(ctx, global, "terustDispatch");
    flush = JS_GetPropertyStr(ctx, global, "terustFlush");
    JS_FreeValue(ctx, global);
    frame = JS_UNDEFINED;
    if (JS_IsFunction(ctx, app) && JS_IsFunction(ctx, flush)) return 1;
    JS_ThrowTypeError(ctx, "Missing plugin entry point (render)");
    return failed();
}

uint64_t dispatch_bundle(const uint8_t *buf, size_t len) {
    if (!ctx || !JS_IsFunction(ctx, app)) return 0;
    JS_FreeValue(ctx, frame);
    frame = JS_UNDEFINED;
    JSValue arg = JS_NewArrayBufferCopy(ctx, buf, len);
    if (JS_IsException(arg)) return failed();
    JSValue value = JS_Call(ctx, app, JS_UNDEFINED, 1, &arg);
    JS_FreeValue(ctx, arg);
    if (JS_IsException(value)) return failed();
    JS_FreeValue(ctx, value);
    // Jobs and JS callbacks share the same per-event Wasmtime deadline.
    JSContext *job_ctx;
    int status;
    do {
        status = JS_ExecutePendingJob(JS_GetRuntime(ctx), &job_ctx);
    } while (status > 0);
    if (status < 0) return failed();
    frame = JS_Call(ctx, flush, JS_UNDEFINED, 0, NULL);
    if (JS_IsException(frame)) return failed();
    size_t n;
    uint8_t *data = JS_GetArrayBuffer(ctx, &n, frame);
    if (!data) return failed();
    return ((uint64_t)(uintptr_t)data << 32) | n;
}

const char *render(const char *code, size_t len, const char *input, size_t size) {
    if (!ctx) {
        if (len == 0) return NULL;
        JSRuntime *rt = JS_NewRuntime();
        if (!rt) return NULL;
        ctx = JS_NewContextRaw(rt);
        if (!ctx) return NULL;
        JS_AddIntrinsicBaseObjects(ctx);
        JS_AddIntrinsicEval(ctx);
        JS_AddIntrinsicJSON(ctx);
        JSValue evaluated = JS_Eval(ctx, code, len, "plugin.js", JS_EVAL_TYPE_GLOBAL);
        if (JS_IsException(evaluated)) return NULL;
        JS_FreeValue(ctx, evaluated);
        JSValue global = JS_GetGlobalObject(ctx);
        app = JS_GetPropertyStr(ctx, global, "render");
        JS_FreeValue(ctx, global);
        if (!JS_IsFunction(ctx, app)) return NULL;
    }
    if (result) {
        JS_FreeCString(ctx, result);
        result = NULL;
    }
    JSValue arg = JS_ParseJSON(ctx, input, size, "props");
    if (JS_IsException(arg)) return NULL;
    JSValue value = JS_Call(ctx, app, JS_UNDEFINED, 1, &arg);
    JS_FreeValue(ctx, arg);
    if (JS_IsException(value)) return NULL;
    JSValue json = JS_JSONStringify(ctx, value, JS_UNDEFINED, JS_UNDEFINED);
    JS_FreeValue(ctx, value);
    if (JS_IsException(json)) return NULL;
    result = JS_ToCString(ctx, json);
    JS_FreeValue(ctx, json);
    return result;
}
