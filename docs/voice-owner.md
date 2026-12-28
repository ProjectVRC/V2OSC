# Who takes the voice commands

Two programs that hear "computer, hat on" and both act on it flip the hat twice. This page
describes a claim that any Windows program with VRChat voice commands can use, so that only one of
them listens at a time. It covers continuous listening only. Running side by side, tracking, typed
commands and a recording the user starts by hand need no claim.

## The claim

The claim is a named Win32 mutex object:

```
Local\VRChatVoiceCommands
```

**Its existence is the claim.** Nobody waits on it or owns it. A program has the claim while it
holds a handle from the call that created the object. The name is exact, including case. `Local\`
limits it to the Windows session, so two signed-in users do not affect each other.

### Take it, before opening the microphone

1. Call `CreateMutexW(NULL, FALSE, L"Local\\VRChatVoiceCommands")` and read `GetLastError()` at once.
2. Decide by the result:

| Handle | Last error | Meaning |
| --- | --- | --- |
| valid | not `ERROR_ALREADY_EXISTS` | You have the claim. Keep the handle open while you listen. |
| valid | `ERROR_ALREADY_EXISTS` (183) | Another program has it. **Close this handle at once** and do not listen. |
| NULL | `ERROR_ACCESS_DENIED` (5) | Another program has it, running as administrator. Do not listen. |
| NULL | anything else | The claim does not work here. Carry on as if it did not exist. |

3. When refused, try up to twice more, 50 ms apart. Another program's refused attempt keeps the
   object alive for an instant, even if the holder has just let go.

### Release it

Call `CloseHandle` as soon as continuous listening stops: on pause, when the microphone fails or is
unplugged, and on exit. Do not hold it while paused.

If the holder crashes or is killed, Windows closes its handles and the claim is free again. There
is nothing to clean up and no abandoned state to handle.

### Rules

- Pass `FALSE` for the initial owner, and never call `WaitForSingleObject` or `ReleaseMutex`. A mutex
  is owned by a thread; a handle belongs to the process and can be closed from any thread.
- Pass `NULL` security attributes, so child processes do not inherit the handle and outlive you
  with it.
- Keep one handle per process. A second `CreateMutexW` in the same process also reports
  `ERROR_ALREADY_EXISTS`.
- To see whether the claim is free, take it. Do not poll it while you are not listening: each look
  can get in the way of someone else's attempt.
- When refused, tell the user and leave the choice to them. Do not start by yourself when the claim
  comes free, and do not ask the holder to stop.
- A user may choose to listen anyway. Take the claim if it is free, and listen without it if not.

### Examples

Rust, with `windows-sys`:

```rust
let name: Vec<u16> = "Local\\VRChatVoiceCommands\0".encode_utf16().collect();
let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
let error = unsafe { GetLastError() };
let refused = if handle.is_null() { error == ERROR_ACCESS_DENIED } else { error == ERROR_ALREADY_EXISTS };
if refused && !handle.is_null() {
    unsafe { CloseHandle(handle) };
}
```

Python:

```python
import ctypes
from ctypes import wintypes

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
kernel32.CreateMutexW.argtypes = [wintypes.LPVOID, wintypes.BOOL, wintypes.LPCWSTR]
kernel32.CreateMutexW.restype = wintypes.HANDLE
kernel32.CloseHandle.argtypes = [wintypes.HANDLE]

handle = kernel32.CreateMutexW(None, False, r"Local\VRChatVoiceCommands")
error = ctypes.get_last_error()
refused = error == (183 if handle else 5)
if refused and handle:
    kernel32.CloseHandle(handle)
```

## Programs that do not know the claim

V2OSC also looks for two programs by name: `vrcxd-agent.exe` and another `V2OSC.exe`, which is the
Python edition. It asks Windows which processes are recording, through the documented audio session
API: for every active capture device, `IAudioSessionManager2` lists the sessions, and
`IAudioSessionControl2` gives the state and process id of each. One of the two counts as listening
while its process has an active session. V2OSC never opens a microphone to find out, and no other
program that records is ever reported.

V2OSC looks when you press Resume and every four seconds while it listens. If one of them has the
microphone, V2OSC pauses, gives up its claim and says why. It does not resume by itself.

This cannot tell what the microphone is used for. A `vrcxd-agent.exe` that only calibrates counts
too, and a Python edition started from source runs as `python.exe` and is not seen. Programs that
use the claim do not need this check for each other, but V2OSC still applies it to these two names.
