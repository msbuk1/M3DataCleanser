# On-device LLMs for mapping and cleansing

**Status:** Research note for the M3 Migration Workbench; this does not change the Wayfinder map or authorize implementation.\
**Research date:** 2026-12-02.

## Bottom line

**Do not add an LLM to Release 1.** The canonical [Wayfinder map](https://github.com/msbuk1/M3DataCleanser/issues/1) defines Release 1 as deterministic workflow automation and explicitly excludes AI/Copilot. The [build plan](https://github.com/msbuk1/M3DataCleanser/blob/main/BUILD_PLAN.md) keeps domain rules in Rust and limits Python to file reading, pandas recipes, and Excel writing.

The user reports that testing SmolLM2 models with a mock CSV was **not useful** (specific variants, prompts, and metrics were not recorded). This negative smoke-test result weakens the case for adding a lightweight generative model. Do not package SmolLM2 or move to a larger model by default. If mapping assistance is still worth exploring, first compare the existing deterministic mapper with a small embedding-based candidate ranker; only test another LLM if there is a specific task and a measurable success criterion. Published benchmarks do not establish accuracy on M3 mapping or cleansing tasks. ([MiniLM model card](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2), [SmolLM2-360M model card](https://huggingface.co/HuggingFaceTB/SmolLM2-360M-Instruct), [Ollama quantized tag](https://ollama.com/library/smollm2:360m-instruct-q4_0))

**Do not use model output to change actual rows.** Preserve deterministic cleansing, mapping validation, `src_row`, approval, and evidence. The map sets a 10,000-row-per-target scale and says large tables flow through Parquet while the frontend gets previews/pages; the model should not receive or process the whole table. ([Wayfinder map](https://github.com/msbuk1/M3DataCleanser/issues/1), [build plan: data rules and architecture](https://github.com/msbuk1/M3DataCleanser/blob/main/BUILD_PLAN.md))

## Fit to the three requested jobs

| Job | Potential benefit | Safe boundary |
|---|---|---|
| **Mapping suggestions** | **Best candidate for a pilot.** A model could rank likely MI input fields when spreadsheet headers are abbreviated, inconsistent, or business-language descriptions. Ground suggestions in the curated target contract, authoritative MI input metadata, known aliases, and deterministic column profiles; return a short ranked list with evidence for a consultant to accept/edit/reject. The map already makes MI input metadata the mapping authority and defines curated targets. ([Wayfinder map](https://github.com/msbuk1/M3DataCleanser/issues/1), [build plan](https://github.com/msbuk1/M3DataCleanser/blob/main/BUILD_PLAN.md)) | The model may suggest only fields present in the selected target’s MI metadata snapshot. Rust must verify the field, type, required status, uniqueness, and target constraints; no model suggestion can satisfy or bypass validation. MDP remains advisory physical context, not mapping authority. ([Wayfinder map](https://github.com/msbuk1/M3DataCleanser/issues/1)) |
| **Cleansing-plan authoring/suggestions** | **Plausible secondary use.** A model could turn “standardize these country values” into a draft sequence using only the existing, enumerated cleansing operations, or explain profile findings in plain language. The current plan is an ordered, reviewable pipeline with a column trace and defined deterministic operations. ([build plan: cleansing plan](https://github.com/msbuk1/M3DataCleanser/blob/main/BUILD_PLAN.md)) | Return a closed, versioned plan schema: allowlisted operation names and validated parameters only. Show the proposed steps and deterministic before/after preview; require explicit consultant approval and save the accepted plan through Rust. Do not generate Python, arbitrary executable expressions, or opaque “clean this” transforms. |
| **Applying routines to actual rows** | **Not recommended.** Once the approved plan exists, the current pandas adapter is specifically the place for deterministic recipe execution. A language model adds no necessary capability to running those known operations and cannot be treated as a repeatable transformation contract. ([build plan: ownership and test strategy](https://github.com/msbuk1/M3DataCleanser/blob/main/BUILD_PLAN.md)) | Never apply model-generated values or code directly to rows. The model can propose a rule; the existing deterministic engine applies the approved rule, preserving `src_row`, output validation, and repeatability. Do not stream rows through a model or include whole tables in prompts. ([Wayfinder map](https://github.com/msbuk1/M3DataCleanser/issues/1), [build plan](https://github.com/msbuk1/M3DataCleanser/blob/main/BUILD_PLAN.md)) |

For mapping and plan suggestions, prefer source headers, deterministic profile statistics, code aliases, MI field descriptions, and—only when necessary—explicitly approved, redacted example values. Keep raw source rows in the local data pipeline and never put row content in application or model-runtime logs, consistent with the project’s metadata-only logging constraint. ([Wayfinder map](https://github.com/msbuk1/M3DataCleanser/issues/1), [build plan](https://github.com/msbuk1/M3DataCleanser/blob/main/BUILD_PLAN.md))

## Lightweight candidates for Windows x64 (availability checked 2026-12-02)

| Candidate | License and size | Published local footprint | Fit and caveats |
|---|---|---|---|
| **all-MiniLM-L6-v2 (embedding model, not an LLM)** | Apache-2.0; 22.7M parameters; maps text to 384-dimensional vectors for semantic similarity/search. ([Model card](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2)) | The model weights are about 91 MB. ([Model files](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2/tree/main)) | **Best first lightweight mapping baseline.** Embed source headers and MI field names/descriptions, then rank candidates alongside existing aliases and deterministic checks. It cannot explain a user’s request or draft a cleansing plan, and its English focus may not suit every tenant. Compare it with the current heuristic mapper before adding a generative model. |
| **SmolLM2 family** | Apache-2.0; variants include 360M parameters; English-focused. The model publisher describes the family as light enough to run on-device. ([Model card](https://huggingface.co/HuggingFaceTB/SmolLM2-360M-Instruct)) | The 360M Q4_0 Ollama artifact is about 229 MB. ([Ollama quantized tag](https://ollama.com/library/smollm2:360m-instruct-q4_0)) | **Tested by the user with a mock CSV and found not useful.** No variant, prompt, or scored results were provided, so this is a practical negative signal rather than a formal benchmark. Do not recommend packaging it; reconsider only if a materially different model/task framing has an explicit evaluation plan. |
| **Gemma 3 270M IT** | 270M parameters; 32K context. Access and use are subject to Google’s Gemma Terms, not Apache-2.0. ([Model card](https://huggingface.co/google/gemma-3-270m-it), [terms](https://ai.google.dev/gemma/terms)) | Ollama’s Q8_0 tag is about 292 MB. ([Ollama tag](https://ollama.com/library/gemma3:270m)) | **Size-matched alternate only.** Its instruction-tuned card reports 51.2 on IFEval, but that general result does not imply M3 accuracy. Review the Gemma terms before redistribution; SmolLM2’s Apache-2.0 licensing is simpler for a product bundle. ([Model card](https://huggingface.co/google/gemma-3-270m-it)) |
| **Qwen3.5-0.8B** | Apache-2.0; 0.8B parameters. The publisher describes this size as intended for prototyping, task-specific fine-tuning, and research/development. ([Model card](https://huggingface.co/Qwen/Qwen3.5-0.8B)) | Ollama’s local tag is about 1.2 GB, including language-model and vision-projector artifacts; this is download size, not peak RAM. ([Ollama tag](https://ollama.com/library/qwen3.5:0.8b)) | **Not tested; no recommendation to try it yet.** Its larger footprint would need to be justified by a concrete task where the deterministic/embedding approach falls short. |

Given the negative SmolLM2 test, do not start with the earlier 3.8B–4B candidates (Phi-4-mini-instruct, Qwen3.5-4B, or Gemma 4 E4B), the 2B Qwen model, or the 0.8B Qwen model. A smaller package did not make the mock-CSV workflow useful. The <100 MB embedding baseline remains an untested alternative for ranking mapping candidates, not a proven improvement. Recheck model pages only if a later evaluation justifies another model trial.

No reviewed model owner publishes an M3-specific accuracy result or a universal minimum-RAM guarantee for these workloads. Download size is not peak inference memory; measure cold/warm latency and peak system RAM on target Windows x64 machines with the application open. Keep prompts and outputs short. The user’s negative SmolLM2 test means there is no current reason to escalate to the 0.8B model; reconsider it only if a separate, clearly scoped evaluation makes its larger footprint worthwhile. ([SmolLM2 model card](https://huggingface.co/HuggingFaceTB/SmolLM2-360M-Instruct), [Qwen3.5-0.8B model card](https://huggingface.co/Qwen/Qwen3.5-0.8B), [Ollama Qwen3.5 tags](https://ollama.com/library/qwen3.5))

## Runtime and integration trade-offs

- **Ollama — easiest disposable pilot.** Its Windows app is native, supports Windows 10 22H2 or newer, exposes a local API at `http://localhost:11434`, and documents local CPU/GPU support. Its API accepts JSON-schema structured-output formats and generation options such as `num_ctx`; validate every returned object in Rust anyway. The Windows docs also identify local server logs, so inspect logging behavior and ensure prompts/responses cannot leak row data before using real project data. ([Windows docs](https://docs.ollama.com/windows), [hardware support](https://docs.ollama.com/gpu), [structured outputs](https://docs.ollama.com/capabilities/structured-outputs), [API](https://docs.ollama.com/api/chat))
- **llama.cpp — good candidate for a controlled local sidecar.** Its project provides Windows x64 CPU binaries (including AVX2 variants) and GPU builds; the Qwen documentation describes its local HTTP server on localhost with an OpenAI-compatible API. llama.cpp can constrain output with GBNF and a subset of JSON Schema, but unsupported schema features may be skipped silently. Rust must parse and validate output independently; do not treat constrained decoding as domain validation. ([llama.cpp README/build docs](https://github.com/ggml-org/llama.cpp), [Qwen local llama.cpp guide](https://qwen.readthedocs.io/en/latest/run_locally/llama.cpp.html), [GBNF/JSON-schema guide](https://github.com/ggml-org/llama.cpp/blob/master/grammars/README.md))
- **ONNX Runtime — consider for the tiny embedding baseline, not to shrink an LLM.** `all-MiniLM-L6-v2` is available in ONNX-compatible formats and can rank semantic matches without text generation. This may be a better fit than bundling a generative model when the goal is only field-candidate ranking; benchmark the actual CPU runtime/package and validate its results with the existing mapper. ([MiniLM model files](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2/tree/main), [ONNX Runtime quantization/runtime docs](https://onnxruntime.ai/docs/performance/model-optimizations/quantization.html))

An on-device model avoids sending its prompt to a hosted inference endpoint only if the selected runtime/model is actually run locally; local inference does not by itself prove that logs, crash reports, or optional cloud modes are safe. Prefer explicit local model IDs, localhost-only networking, no external tools, no prompt/response logging, and model download only after user opt-in. Keep the model/runtime outside the project evidence data path unless the user accepts a suggestion; record the model revision/hash, quantization, runtime version, prompt-template version, and human decision as metadata if a later product records AI-assisted suggestions. ([Ollama local/cloud and Windows docs](https://docs.ollama.com/windows), [Wayfinder map](https://github.com/msbuk1/M3DataCleanser/issues/1))

## User-reported local test

The user tested SmolLM2 models using a mock CSV and reported that they were not useful. The result is recorded as practical feedback, not a scored benchmark: exact model variants, prompts, expected outputs, and quality criteria were not specified. It is enough to reject SmolLM2 as a current product candidate, but it does not establish that all LLMs or an embedding-based mapper would fail.

## Narrow later evaluation

1. **Keep it outside Release 1.** Use a local research harness and sanitized/golden examples, not the production workflow. The map excludes AI/Copilot from Release 1. ([Wayfinder map](https://github.com/msbuk1/M3DataCleanser/issues/1))
2. **Do not repeat the SmolLM2 trial by default.** If mapping suggestions remain a priority, compare the deterministic mapper with all-MiniLM-L6-v2 embeddings on representative, sanitized mapping examples. Test any new LLM only when a clearly defined task and success criterion justify its size and complexity. ([MiniLM model card](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2))
3. **Measure mapping and plan authoring separately.** For mappings, report top-1/top-3 correctness, valid-MI-field rate, abstention rate, consultant accept/edit/reject rate, and review time. For cleansing plans, measure whether the suggested allowlisted operations/parameters match the approved plan and whether a consultant finds them useful. Published general benchmarks are not substitutes for these task-specific measures. ([SmolLM2 model card](https://huggingface.co/HuggingFaceTB/SmolLM2-360M-Instruct), [Gemma 3 270M model card](https://huggingface.co/google/gemma-3-270m-it))
4. **Do not test model execution on rows.** Apply only a human-approved, saved plan using the existing deterministic engine; compare repeated outputs and golden fixtures, including `src_row`, validation issues, and export. Benchmark the existing 10,000-row target path separately. ([Wayfinder map](https://github.com/msbuk1/M3DataCleanser/issues/1), [build plan](https://github.com/msbuk1/M3DataCleanser/blob/main/BUILD_PLAN.md))
5. **Make privacy and validity hard gates.** Test CPU-only and GPU-capable Windows hardware where available; record cold/warm latency, peak memory, and download size. Scan application/runtime logs and observe network activity with synthetic data; reject any setup that logs row values or sends prompts remotely. No suggested mapping or plan may persist until human approval and Rust validation, and no suggestion may bypass required-field, type, length, coverage, or approval checks. ([Wayfinder map](https://github.com/msbuk1/M3DataCleanser/issues/1), [build plan](https://github.com/msbuk1/M3DataCleanser/blob/main/BUILD_PLAN.md))

The current user test does not justify adding an LLM. Revisit only if a later evaluation shows measurable time saved or better reviewed suggestions over the deterministic baseline, with no weakening of validation, provenance, privacy, or repeatability. Otherwise, keep the current deterministic workflow.

## Primary sources

- [Wayfinder map — M3 Migration Workbench](https://github.com/msbuk1/M3DataCleanser/issues/1)
- [Release 1 build plan](https://github.com/msbuk1/M3DataCleanser/blob/main/BUILD_PLAN.md)
- [Qwen3.5-4B model card](https://huggingface.co/Qwen/Qwen3.5-4B)
- [Qwen3.5-0.8B model card](https://huggingface.co/Qwen/Qwen3.5-0.8B)
- [Qwen3.5-2B model card](https://huggingface.co/Qwen/Qwen3.5-2B)
- [SmolLM2-360M-Instruct model card](https://huggingface.co/HuggingFaceTB/SmolLM2-360M-Instruct)
- [Ollama SmolLM2-360M-Instruct Q4_0 tag and size](https://ollama.com/library/smollm2:360m-instruct-q4_0)
- [Gemma 3 270M IT model card](https://huggingface.co/google/gemma-3-270m-it)
- [Gemma terms of use](https://ai.google.dev/gemma/terms)
- [Ollama Gemma 3 270M tag and size](https://ollama.com/library/gemma3:270m)
- [Qwen3.8 official repository and release list](https://github.com/QwenLM/Qwen3.8)
- [Ollama Qwen3.5-4B model listing](https://ollama.com/library/qwen3.5:4b)
- [Ollama Qwen3.5-0.8B tag and size](https://ollama.com/library/qwen3.5:0.8b)
- [Ollama Qwen3.5-2B Q4_K_M tag and size](https://ollama.com/library/qwen3.5:2b-q4_K_M)
- [Sentence Transformers all-MiniLM-L6-v2 model card](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2)
- [Sentence Transformers all-MiniLM-L6-v2 model files](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2/tree/main)
- [Ollama Windows requirements](https://docs.ollama.com/windows)
- [Ollama hardware support](https://docs.ollama.com/gpu)
- [Ollama structured outputs](https://docs.ollama.com/capabilities/structured-outputs)
- [Microsoft Phi-4-mini-instruct model card](https://huggingface.co/microsoft/Phi-4-mini-instruct)
- [Microsoft Phi-4-mini-instruct ONNX model card](https://huggingface.co/microsoft/Phi-4-mini-instruct-onnx)
- [Microsoft Phi-4-mini ONNX CPU INT4 model files](https://huggingface.co/microsoft/Phi-4-mini-instruct-onnx/tree/main/cpu_and_mobile/cpu-int4-rtn-block-32-acc-level-4)
- [ONNX Runtime GenAI installation](https://onnxruntime.ai/docs/genai/howto/install.html)
- [ONNX Runtime GenAI C++ API](https://onnxruntime.ai/docs/genai/api/cpp.html)
- [Microsoft Windows GenAI walkthrough and x64 note](https://learn.microsoft.com/en-us/windows/ai/models/get-started-models-genai)
- [Gemma 4 model card and license](https://ai.google.dev/gemma/docs/core/model-card-4)
- [Gemma 4 memory and quantization guidance](https://ai.google.dev/gemma/docs/core)
- [Ollama Gemma 4 model listing](https://ollama.com/library/gemma4)
- [Qwen local llama.cpp guide](https://qwen.readthedocs.io/en/latest/run_locally/llama.cpp.html)
- [llama.cpp GBNF and JSON-schema guide](https://github.com/ggml-org/llama.cpp/blob/master/grammars/README.md)
