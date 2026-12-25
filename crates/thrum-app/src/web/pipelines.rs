//! Pipelines side by side in a page.
//!
//! A browser compiles one pipeline after another in `createComputePipeline` and
//! `createRenderPipeline`, and side by side in their `Async` forms. wgpu calls only the first two, so
//! while a scope is open they return a stand-in, and an encoder that is given one takes the pipeline
//! it stands for. A pipeline that a command needs before the scope ends is made at once, as before.

use js_sys::{Array, Promise};
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen(inline_js = "
const KINDS = ['createComputePipeline', 'createRenderPipeline'];
const native = Object.fromEntries(KINDS.map(kind => [kind, globalThis.GPUDevice?.prototype[kind]]));
let open = 0;
let asked = [];
let compiling = [];
let failures = [];

class Pipeline {
    #device; #kind; #descriptor; #made;
    constructor(device, kind, descriptor) {
        this.#device = device;
        this.#kind = kind;
        this.#descriptor = descriptor;
    }
    get label() { return this.#descriptor.label ?? ''; }
    get made() { return this.#made ??= native[this.#kind].call(this.#device, this.#descriptor); }
    getBindGroupLayout(index) { return this.made.getBindGroupLayout(index); }
    async compile(into) {
        if (this.#made) return;
        try {
            const made = await this.#device[`${this.#kind}Async`](this.#descriptor);
            this.#made ??= made;
        } catch (error) {
            into.push(`${this.label || 'a pipeline with no label'}: ${error.message}`);
        }
    }
}

function start() {
    for (const pipeline of asked.splice(0)) compiling.push(pipeline.compile(failures));
}

export function beginPipelines() {
    if (open++) return;
    // A scope before this one may have given up, or still wait. Its failures are not this one's.
    compiling = [];
    failures = [];
    for (const kind of KINDS) {
        GPUDevice.prototype[kind] = function (descriptor) {
            const pipeline = new Pipeline(this, kind, descriptor);
            // The scope's own code runs first, so what it uses straight away is compiled once.
            if (asked.push(pipeline) === 1) queueMicrotask(start);
            return pipeline;
        };
    }
}

export function endPipelines() {
    if (--open) return;
    for (const kind of KINDS) GPUDevice.prototype[kind] = native[kind];
    start();
}

export async function pipelinesCompiled() {
    const [waiting, refused] = [compiling, failures];
    while (waiting.length) await Promise.all(waiting.splice(0));
    return refused;
}

for (const encoder of ['GPUComputePassEncoder', 'GPURenderPassEncoder', 'GPURenderBundleEncoder']) {
    const { prototype } = globalThis[encoder] ?? {};
    const set = prototype?.setPipeline;
    if (set) prototype.setPipeline = function (pipeline) {
        set.call(this, pipeline instanceof Pipeline ? pipeline.made : pipeline);
    };
}
")]
extern "C" {
    #[wasm_bindgen(js_name = beginPipelines)]
    fn begin();
    #[wasm_bindgen(js_name = endPipelines)]
    fn end();
    #[wasm_bindgen(js_name = pipelinesCompiled)]
    fn compiled() -> Promise;
}

struct Scope;

impl Scope {
    fn begin() -> Self {
        begin();
        Self
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        end();
    }
}

/// Prepare something with its pipelines side by side, and return once every one of them is ready.
/// `failed` makes an error of the names and messages of those that the browser could not build.
pub(super) async fn together<T, E>(
    prepare: impl Future<Output = Result<T, E>>,
    failed: impl FnOnce(String) -> E,
) -> Result<T, E> {
    let scope = Scope::begin();
    // Boxed, because a preparation's state is kilobytes and a page's stack is small.
    let prepared = Box::pin(prepare).await;
    drop(scope);
    let prepared = prepared?;
    let failures = JsFuture::from(compiled()).await.unwrap_or_default();
    let failures: Vec<_> = Array::from(&failures)
        .iter()
        .filter_map(|line| line.as_string())
        .collect();
    if failures.is_empty() {
        Ok(prepared)
    } else {
        Err(failed(failures.join("\n")))
    }
}
