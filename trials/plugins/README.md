# Trials for plugins

These are the trials of step 1 in [0018-plugins.md](../../docs/decisions/0018-plugins.md): what a call costs, what a plugin's program costs, what the system can refuse it, whether bad plugins harm the server, and whether the same file runs in browsers. This isn't production code. It's a workspace of its own, and nothing in the CMS uses it.

**Measured** on 28 December 2026 with Wasmtime 48.0.12, on an Apple M5 Max with 18 processors and 128 GB, macOS 26. "Linux" is Docker 29.10 with its default settings on the same Mac (ARM, kernel 7.3.7, in OrbStack's virtual machine). A small server is several times slower.

## In short

| Question | Answer |
| --- | --- |
| Is a call under 1 ms? | Yes. The median is 0.01 to 0.16 ms, and 99 of 100 are under 0.3 ms when the computer isn't busy. |
| Is an idle plugin under 20 MB? | Only when its program starts from code that is compiled already: 3 to 12 MB. The program that compiled it keeps up to 73 MB. |
| Can the system refuse it everything? | Yes, in Docker's default settings on ARM, and on macOS. |
| Does the server live through bad plugins? | Yes, through all 31 that we tried. |
| Does the same file run in browsers? | Yes, in Chromium, Firefox and WebKit, with the same answers. |

## How to run them

```sh
./run.sh calls              # or check, start, memory, compile, refusals, limits, answers
./run.sh --docker calls     # the same in Docker, with its default settings
FEATURES=pool,parallel ./run.sh calls   # two more parts of Wasmtime, to compare with
./mac-signing.sh            # after ./run.sh answers

./run.sh answers
cd browser && npm install && npx playwright install && npm test
```

## 1. A call

One plugin (75 kB), a clean copy of it for each call, and JSON both ways. The time is from the question as JSON to the answer read as JSON, over about 20,000 calls. The load of the Mac was 5 to 8.

| | Payload | Mac, median | Mac, p99 | Linux, median | Linux, p99 |
| --- | --- | --- | --- | --- | --- |
| inside the server, to compare | one title | 0.023 ms | 0.034 ms | 0.007 ms | 0.013 ms |
| only the pipe, without a plugin | one title | 0.006 ms | 0.009 ms | 0.001 ms | 0.002 ms |
| **own program** | one title | 0.031 ms | 0.082 ms | 0.010 ms | 0.016 ms |
| **own program, 5 ms between calls** | one title | 0.065 ms | 0.235 ms | 0.056 ms | 0.112 ms |
| own program, asynchronous server | one title | 0.036 ms | 0.050 ms | 0.011 ms | 0.018 ms |
| own program, no walls | one title | 0.031 ms | 0.049 ms | 0.010 ms | 0.018 ms |
| own program, no clock inside | one title | 0.031 ms | 0.047 ms | 0.010 ms | 0.019 ms |
| inside the server, to compare | 50 titles | 0.050 ms | 0.066 ms | 0.039 ms | 0.047 ms |
| only the pipe, without a plugin | 50 titles | 0.020 ms | 0.027 ms | 0.015 ms | 0.021 ms |
| **own program** | 50 titles | 0.070 ms | 0.107 ms | 0.055 ms | 0.126 ms |
| **own program, 5 ms between calls** | 50 titles | 0.151 ms | 0.280 ms | 0.159 ms | 0.241 ms |
| own program, asynchronous server | 50 titles | 0.072 ms | 0.090 ms | 0.053 ms | 0.075 ms |
| inside the server, to compare | one title, asks once | 0.015 ms | 0.022 ms | 0.008 ms | 0.011 ms |
| **own program** | one title, asks once | 0.028 ms | 0.048 ms | 0.012 ms | 0.019 ms |
| **own program, 5 ms between calls** | one title, asks once | 0.086 ms | 0.164 ms | 0.072 ms | 0.137 ms |
| own program, asynchronous server | one title, asks once | 0.044 ms | 0.059 ms | 0.017 ms | 0.024 ms |

- **The program of its own costs 0.003 to 0.02 ms for each call, one after the other.** Most of the time is the plugin's own: a clean copy, and reading and writing JSON.
- **A call after a pause costs more,** because the processor has to wake up. That's how most calls on a small site are, so those rows are the ones to look at. They have only about 330 to 460 calls, so their longest times say little.
- **We doubted the numbers, so we checked them.** `check` makes 500,000 calls, looks at each answer, and was timed from outside as well. On Linux it took 10.7 seconds with starting and stopping, while the program itself said 10.4, or 0.02 ms for each call. The load was 16 then.
- **Neither the walls nor the clock inside cost anything we could measure.**
- Copying memory only when it's written to (`memory_init_cow`) made calls a little slower on Linux, and would need more from the system than the filter allows. It's off.
- Setting memory aside beforehand (Wasmtime's `pooling-allocator`) saved 0.004 ms of 0.020 on the Mac. That isn't worth another part of the engine.
- **A busy computer shows.** In a second run on the Mac, other work began while the plugin asked once: the median was 0.049 ms, but p99 with pauses was 14 ms, and the longest call took 28 ms. The limit of 100 ms is time on the clock, so a server that is busy enough would end honest calls too.

## 2. A plugin's program

Memory in MB. "Own" is what only this program has. On a Mac, that's the footprint, which Activity Monitor shows. "Share" adds its part of what programs have in common, and macOS doesn't say it.

| | Mac, own | Linux, own | Linux, share |
| --- | --- | --- | --- |
| The program before Wasmtime | 1.3 | 0.3 | 1.7 |
| With Wasmtime and the walls | 4.3 | 1.8 | 3.3 |
| Small plugin (75 kB), from compiled code | 4.9 | 2.7 | 4.2 |
| Large plugin (1.6 MB), from compiled code | 11.9 | 6.1 | 7.6 |
| Small plugin, in the program that compiled it | 9.9 | 7.2 | 8.7 |
| Large plugin, in the program that compiled it | **72.8** | **18.4** | 19.8 |

1,000 calls added 0.3 MB at most. On Linux, the large one had 49 MB until the C library was told to give memory back (`malloc_trim`). macOS gave none back when asked.

**The CMS is a larger program than this one.** Released version 0.3.0, started as the picture worker and waiting, has 1.9 MB of its own on Linux where this trial has 0.3. So add about 1.6 MB there. We didn't measure that on a Mac.

From starting the program until it takes calls, with the load at 5 to 9:

| | wasm | compiled | Mac | Linux |
| --- | --- | --- | --- | --- |
| Small, compiled | 75 kB | 0.2 MB | 37 ms | 34 ms |
| Small, from compiled code | | | 5 ms | 1 ms |
| Large, compiled | 1.6 MB | 3.5 MB | 586 ms | 648 ms |
| Large, from compiled code | | | 7 ms | 5 ms |

Compiling used one processor. In a second run with a load of 9 to 14, one processor took 1,063 ms for the large one, and all 18 took 114 ms. That needs threads, and so a weaker filter while compiling.

Compiled code only loads with the same version and the same settings of Wasmtime. Loading it means trusting it, so it must only ever be loaded in that plugin's own program, never in the server.

## 3. What the system refuses

Tried from inside, after the walls were up and before the plugin was read. Each was tried without walls first, so that we know that it works otherwise.

**Linux, Docker with default settings, ARM:**

| Tried from inside | no walls | limits | landlock | seccomp | landlock + limits + seccomp |
| --- | --- | --- | --- | --- | --- |
| read the site's file | GOT IT | EMFILE | EACCES | EPERM | EPERM |
| write a new file | GOT IT | EMFILE | EACCES | EPERM | EPERM |
| list a folder | GOT IT | EMFILE | EACCES | EPERM | EPERM |
| ask if a file exists | GOT IT | GOT IT | GOT IT | EPERM | EPERM |
| delete a file | GOT IT | GOT IT | EACCES | EPERM | EPERM |
| connect with TCP | GOT IT | EMFILE | EACCES | EPERM | EPERM |
| connect to a Unix socket | GOT IT | EMFILE | GOT IT | EPERM | EPERM |
| send with UDP | GOT IT | EMFILE | GOT IT | EPERM | EPERM |
| start another program | GOT IT | EAGAIN | EACCES | EPERM | EPERM |
| copy itself (fork) | GOT IT | EAGAIN | GOT IT | EPERM | EPERM |
| send a signal to the server | GOT IT | GOT IT | EPERM | EPERM | EPERM |
| start a thread | GOT IT | EAGAIN | GOT IT | EPERM | EPERM |
| memory that is code and changeable | GOT IT | GOT IT | GOT IT | EPERM | EPERM |
| make new code | GOT IT | GOT IT | GOT IT | GOT IT | GOT IT |
| read the server's settings | GOT IT | EMFILE | EACCES | EPERM | EPERM |
| read the server's memory | GOT IT | GOT IT | EPERM | EPERM | EPERM |
| **The plugin compiles and answers** | yes | yes | yes | yes | yes |

- **Landlock** (version 11 here) and **seccomp** both work in Docker without any setting, also as an administrator in the container, and with `--cap-drop ALL --read-only --security-opt no-new-privileges`.
- **Seccomp does nearly all of it alone.** Landlock lets through Unix sockets, UDP, asking whether a file exists, and copying itself. So a system without Landlock loses little, and one without seccomp loses much.
- **What must stay allowed:** 27 questions to the system. Among them are `mmap` and `mprotect`, but never for memory that is code and changeable at once. ARM also needs `membarrier`. After compiling, a second filter refuses all new code, and the plugin still runs.
- **The order matters.** Landlock is for each thread and comes first, then the clock's thread, and then seccomp for all threads. A new thread asks the system for things before it begins. When the filter came before that, the program ended now and then ("rseq registration failed"). So the clock says when it has begun.
- With a filter that ends the program instead of giving an error, a refused question ends it with signal 31, and an honest plugin still works.
- A site that runs in an emulated container (x86-64 on this Mac) has neither wall: Landlock says "not implemented" and seccomp "invalid argument". **We couldn't test real x86-64.** The filter compiles for it, and that's all we know.

**macOS 26:**

| Tried from inside | no walls | limits | pure-computation | sandbox | limits + sandbox |
| --- | --- | --- | --- | --- | --- |
| read the site's file | GOT IT | EMFILE | EPERM | EPERM | EMFILE |
| write a new file | GOT IT | EMFILE | EPERM | EPERM | EMFILE |
| list a folder | GOT IT | EMFILE | EPERM | EPERM | EMFILE |
| ask if a file exists | GOT IT | GOT IT | EPERM | EPERM | EPERM |
| delete a file | GOT IT | GOT IT | EPERM | EPERM | EPERM |
| connect with TCP | GOT IT | EMFILE | EPERM | EPERM | EMFILE |
| connect to a Unix socket | GOT IT | EMFILE | EPERM | EPERM | EMFILE |
| send with UDP | GOT IT | EMFILE | EPERM | EPERM | EMFILE |
| start another program | GOT IT | EAGAIN | EPERM | EPERM | EAGAIN |
| copy itself (fork) | GOT IT | EAGAIN | EPERM | EPERM | EAGAIN |
| send a signal to the server | GOT IT | GOT IT | EPERM | EPERM | EPERM |
| start a thread | GOT IT | GOT IT | GOT IT | GOT IT | GOT IT |
| memory that is code and changeable | EACCES | EACCES | EACCES | EACCES | EACCES |
| make new code | GOT IT | GOT IT | GOT IT | GOT IT | GOT IT |
| read the server's memory | refused (5) | refused (5) | refused (5) | refused (5) | refused (5) |
| talk to the keychain's service | GOT IT | GOT IT | refused (1100) | refused (1100) | refused (1100) |
| **The plugin compiles and answers** | yes | yes | yes | yes | yes |

- `sandbox_init` refuses everything we tried, except making new code and threads. Apple has called it deprecated since macOS 10.8, and its header says that it may be removed. The name `pure-computation` is in that header, and does the same as our own text, which Apple doesn't document.
- The old limits of Unix (`RLIMIT_NOFILE`, `RLIMIT_NPROC` and `RLIMIT_FSIZE` at 0) aren't deprecated, and refuse files, connections and programs. They don't refuse deleting a file, signals or the system's own services. They're a second wall for the day the first is gone.
- macOS has no limit on memory that works for this. The server has to look, and end the program. That works: one that took 4 GB was ended after 50 ms, at 400 MB.

**Our Mac releases can't run Wasmtime as they're signed today.** They use the hardened runtime (`--options runtime`), and macOS then ends the program when it first runs compiled code. `mac-signing.sh` shows it:

| Entitlement | |
| --- | --- |
| none, as now | ended by macOS ("CODESIGNING, Invalid Page") |
| `com.apple.security.cs.allow-jit` | the same. It only covers memory that is asked for with `MAP_JIT`, which we don't find in Wasmtime 48's code |
| `com.apple.security.cs.allow-unsigned-executable-memory` | works |

It was tried with a signature for this computer only, not with Apple's approval.

## 4. Bad plugins

The server lived through all of them. Shown for Linux. The Mac gave the same results in similar times.

| The plugin | What stops it | After |
| --- | --- | --- |
| never ends | the clock inside, and the program goes on | 101 ms (Mac at a load of 43: 109 ms) |
| never ends, with the clock inside off | the server ends the program | 152 ms |
| takes all memory | 64 MB, and the call fails | 6 ms |
| calls itself without end, or panics | the engine, and the call fails | under 1 ms |
| asks without end | its own time runs out, but not while it waits | 465 ms (Mac: 1,038 ms) |
| asks or answers with 10 MB | a limit of 1 MB | about 25 ms |
| answers with a place outside its memory, nothing, half a JSON, or 900,000 brackets | checks, and the call fails | under 3 ms |
| has a function of 7 MB, and no limit on functions | 400 MB for the whole program | 1.6 s |
| the same, with a limit of 200 kB | refused before the compiler sees it | 2 ms |
| isn't WebAssembly, is cut off, or lacks what it must have | refused | 2 ms |

Then we let the program itself lie, as if a plugin had taken it over: it says nothing, never reads, says that 4 GB come, writes half an answer or no JSON, asks without end, ends, breaks down, and takes 4 GB. Each cost that one call, and at most 155 ms.

**What we learned:**

- **An answer can be for the wrong call.** A program that answered twice gave its second answer to the next call. Each message needs the number of its call.
- **A clean copy doesn't clean a program that was taken over.** It answers later calls too. Starting it again now and then, which takes 1 to 7 ms, limits that.
- **The clock inside must look at the time,** not count ticks. When we counted, a busy Mac made 100 ms into more than 150.
- **The number of questions in one call needs a limit too.**
- **Ending a program needs its own time limit.** One that was taken over didn't end when asked, and our first version waited forever.
- **When the server is killed, a looping plugin goes on,** unless something in its program looks for the server. The clock's thread does that.
- After an endless loop, a new program answered 11 ms later on Linux and 19 ms on the Mac.

**The size of a function says little about the compiler's work.** What counts is variables and branches together. We wrote functions that are hard on purpose. On Linux, with 2 GB as the most memory and a load of 60 to 80:

| Code | Compiling | Most memory |
| --- | --- | --- |
| The honest plugin of 1.6 MB: its longest function has 40 kB, with 70 variables at most | 1.3 s | 60 MB |
| One function of 7 MB, a straight line | 0.6 s | 274 MB |
| One function of 10 kB, 1,000 variables and branches | 0.2 s | 77 MB |
| One function of 20 kB, the same | 1.0 s | 384 MB |
| One function of 50 kB, the same | ended at the limit | over 1.8 GB |
| One function of 1 MB, 10 variables and branches | ended at the limit | over 1.2 GB |
| 16 MB in 16,000 ordinary functions | 38 s | 474 MB |

On the Mac without a limit, 50 kB took 2.4 GB and 4.8 seconds, 200 kB took 12 GB and 40 seconds. So a limit on the size of functions stops nobody. A limit on the memory and the time of the program that compiles does.

## 5. Browsers

The same 75 kB file, in a worker, with the versions that Playwright 1.66.1 has. The plugin asks once, and the page answers 20 ms later. The plugin is paused meanwhile with `WebAssembly.Suspending` and `WebAssembly.promising`. There's no other way in the trial, so a browser without them would fail.

| | Can pause | Same answers as Wasmtime | Endless loop | All memory, endless recursion |
| --- | --- | --- | --- | --- |
| Chromium 161 | yes | yes, all three | the page ends the worker | an error, and the next call works |
| Firefox 162 | yes | yes, all three | the page ends the worker | the same |
| WebKit 27.2 | yes | yes, all three | the page ends the worker | the same |

A call from the page and back took 1 ms or less in the median, with a very busy Mac. The page's `Content-Security-Policy` needs `'wasm-unsafe-eval'`. It doesn't need `unsafe-eval`. We didn't try older versions, or Safari itself.

## What we didn't test

- Real x86-64, a small server, and older versions of Linux.
- Many calls to one plugin at once. The trial takes one at a time. A plugin that waits two seconds for an answer would hold up all others.
- A real hole in Wasmtime. The walls were tried by our own code in the plugin's place.
- A Mac program that Apple has approved, and Windows.
