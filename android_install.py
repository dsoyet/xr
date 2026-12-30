"""Android 15 deployment inside the caller's physical-device XR mutex."""

import os
import re
import shlex
import subprocess
import time
import uuid
from pathlib import Path

_MODELS = {
    "0708488005901540": "25053RP5CC",
    "47301e5": "25053RT47C",
    "DQPV6LCYU88PZPSW": "25060RK16C",
}
_STORAGE = "MANAGE_EXTERNAL_STORAGE"


def _run(stage: str, command: list[str], timeout: int) -> str:
    try:
        result = subprocess.run(
            command,
            check=False,
            capture_output=True,
            timeout=timeout,
            encoding="utf-8",
            errors="replace",
        )
    except subprocess.TimeoutExpired:
        raise RuntimeError(f"{stage} timed out") from None
    if result.returncode:
        failure = re.search(r"\bINSTALL_[A-Z_]+\b", result.stdout + result.stderr)
        reason = f": {failure[0]}" if failure else ""
        raise RuntimeError(f"{stage} failed (exit {result.returncode}){reason}")
    return result.stdout.strip()


def _check_package(package: str):
    if not re.fullmatch(r"[A-Za-z]\w*(?:\.[A-Za-z]\w*)+", package, re.ASCII):
        raise ValueError("Invalid Android package name")


def _check_manifest(apk: Path, package: str):
    _check_package(package)
    if not apk.is_file() or apk.suffix.lower() != ".apk":
        raise ValueError("Expected an APK file")
    aapt = Path(os.environ["ANDROID_HOME"]) / "build-tools/36.0.0/aapt2.exe"
    data = _run("APK inspection", [str(aapt), "dump", "badging", str(apk)], 15)
    if not data.startswith(f"package: name='{package}' "):
        raise ValueError("Unexpected APK package")
    if (
        f"uses-permission: name='android.permission.{_STORAGE}'"
        not in data.splitlines()
    ):
        raise ValueError("APK does not declare public storage access")


class Device:
    def __init__(self, serial: str):
        if not re.fullmatch(r"[a-zA-Z0-9._:-]+", serial):
            raise ValueError("An explicit ADB transport is required")
        self.serial = serial
        if self.adb("get-state") != "device":
            raise RuntimeError("Android device offline")
        self.physical = self.adb("shell", "getprop", "ro.serialno")
        self.model = self.adb("shell", "getprop", "ro.product.model")
        sdk = self.adb("shell", "getprop", "ro.build.version.sdk")
        if _MODELS.get(self.physical) != self.model or sdk != "35":
            raise RuntimeError("Expected an authorized Android 15 phone or tablet")

        if self.model == "25060RK16C" and (
            self.adb("shell", "getprop", "ro.product.device") != "dali"
            or self.adb("shell", "getprop", "ro.soc.model") != "MT6991"
        ):
            raise RuntimeError("Unexpected K80 Ultra identity")

    def adb(self, *args, timeout=15) -> str:
        operation = args[0] if args[0] != "shell" else args[1].split()[0]
        if operation == "su" and "pm install " in args[1]:
            operation = "package installation"
        return _run(f"ADB {operation}", ["adb", "-s", self.serial, *args], timeout)

    def wake(self):
        self.adb("shell", "input", "keyevent", "KEYCODE_WAKEUP")
        state = self.adb("shell", "dumpsys", "window", "policy")
        if "showing=true" in state and "secure=true" in state:
            raise RuntimeError("Secure keyguard is locked")
        self.adb("shell", "wm", "dismiss-keyguard")

    def granted(self, package: str) -> bool:
        _check_package(package)
        mode = self.adb("shell", "cmd", "appops", "get", "--uid", package, _STORAGE)
        return bool(
            re.search(rf"(?m)^\s*(?:Uid mode:\s*)?{_STORAGE}:\s*allow(?:[;\s]|$)", mode)
        )

    def _authorize(self, package: str) -> str:
        if self.granted(package):
            return "existing"
        try:
            self.adb("shell", "appops", "set", "--uid", package, _STORAGE, "allow")
        except RuntimeError:
            # A failed or timed-out command may have already applied the change.
            pass
        if self.granted(package):
            return "shell"
        self.adb("shell", f"su -c 'cmd appops set --uid {package} {_STORAGE} allow'")
        if not self.granted(package):
            raise RuntimeError("Storage AppOp did not become effective")
        return "root"

    def install(
        self, apk: Path, package: str, *, test: bool = False, authorize: bool = True
    ) -> dict:
        start = time.monotonic()
        _check_manifest(apk, package)
        if self.adb("shell", "getprop", "ro.serialno") != self.physical:
            raise RuntimeError("Device identity changed")
        if not authorize and (
            not test
            or not package.endswith(".test")
            or f"package:{package}"
            in self.adb("shell", "pm", "list", "packages", package).splitlines()
        ):
            raise RuntimeError("Only a fresh test package may skip preauthorization")
        identity = self.adb("shell", "su -c id")
        if not re.match(r"^uid=0(?:\(|\s|$)", identity):
            raise RuntimeError("Root preflight did not return uid=0")

        # Local filenames never enter an Android shell command.
        remote = f"/data/local/tmp/xr-{uuid.uuid4().hex}.apk"
        absent = f"test ! -e {remote} && test ! -L {remote}"
        self.adb("shell", absent)
        try:
            self.adb("push", str(apk.resolve()), remote, timeout=90)
            flags = "-r -t" if test else "-r"
            output = self.adb(
                "shell", f"su -c 'pm install {flags} {remote}'", timeout=120
            )
            if output.splitlines()[-1:] != ["Success"]:
                raise RuntimeError("Package manager did not confirm installation")
        finally:
            self.adb("shell", f"rm -f {remote} && {absent}")

        storage = self._authorize(package) if authorize else "skipped"
        return {
            "model": self.model,
            "root_uid": 0,
            "elapsed_ms": round((time.monotonic() - start) * 1000),
            "cleaned": True,
            "storage": storage,
        }

    def start(self, package: str, *extras: str) -> str:
        _check_package(package)
        result = self.adb(
            "shell",
            "am",
            "start",
            "-W",
            "-n",
            f"{package}/android.app.NativeActivity",
            *(shlex.quote(str(arg)) for arg in extras),
            timeout=45,
        )
        if "Status: ok" not in result:
            raise RuntimeError("NativeActivity launch failed")
        pid = self.adb("shell", "pidof", package)
        if not pid.isdecimal():
            raise RuntimeError("Missing or ambiguous application process")
        return pid
