import ctypes
import fcntl
import os
import struct
import sys
import time

UI_SET_EVBIT = 0x40045564
UI_SET_KEYBIT = 0x40045565
UI_SET_ABSBIT = 0x40045567
UI_DEV_SETUP = 0x405C5503
UI_DEV_CREATE = 0x5501
UI_DEV_DESTROY = 0x5502
EV_KEY, EV_ABS = 1, 3
ABS_X, ABS_Y = 0, 1
BTN_SOUTH, BTN_START, BTN_DPAD_DOWN = 0x130, 0x13B, 0x221


class AbsInfo(ctypes.Structure):
    _fields_ = [
        ("value", ctypes.c_int32),
        ("minimum", ctypes.c_int32),
        ("maximum", ctypes.c_int32),
        ("fuzz", ctypes.c_int32),
        ("flat", ctypes.c_int32),
        ("resolution", ctypes.c_int32),
    ]


class AbsSetup(ctypes.Structure):
    _fields_ = [("code", ctypes.c_uint16), ("absinfo", AbsInfo)]


class InputId(ctypes.Structure):
    _fields_ = [
        ("bustype", ctypes.c_uint16),
        ("vendor", ctypes.c_uint16),
        ("product", ctypes.c_uint16),
        ("version", ctypes.c_uint16),
    ]


class Setup(ctypes.Structure):
    _fields_ = [
        ("id", InputId),
        ("name", ctypes.c_char * 80),
        ("ff_effects_max", ctypes.c_uint32),
    ]


def emit(fd, kind, code, value):
    event = struct.pack("llHHI", 0, 0, kind, code, value & 0xFFFFFFFF)
    os.write(fd, event)


def create():
    fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
    fcntl.ioctl(fd, UI_SET_EVBIT, EV_KEY)
    fcntl.ioctl(fd, UI_SET_EVBIT, EV_ABS)
    for button in (BTN_SOUTH, BTN_START, BTN_DPAD_DOWN, 0x220, 0x222, 0x223, 0x134, 0x135, 0x13A, 0x131, 0x132, 0x133, 0x13C, 0x137, 0x138):
        fcntl.ioctl(fd, UI_SET_KEYBIT, button)
    for axis in (ABS_X, ABS_Y):
        info = AbsInfo(0, -32768, 32767, 0, 0, 0)
        setup = AbsSetup(axis, info)
        fcntl.ioctl(fd, UI_SET_ABSBIT, axis)
        fcntl.ioctl(fd, 0x401C5504, bytes(setup))
    cfg = Setup(InputId(3, 0x045E, 0x02A1, 1), b"Microsoft X-Box 360 pad", 0)
    fcntl.ioctl(fd, UI_DEV_SETUP, bytes(cfg))
    fcntl.ioctl(fd, UI_DEV_CREATE)
    return fd


def sync(fd):
    emit(fd, 0, 0, 0)


def tap(fd, button):
    emit(fd, EV_KEY, button, 1)
    sync(fd)
    time.sleep(0.12)
    emit(fd, EV_KEY, button, 0)
    sync(fd)
    time.sleep(0.4)


if __name__ == "__main__":
    fd = create()
    action = sys.argv[1] if len(sys.argv) > 1 else "dpad"
    if action == "fifo":
        path = sys.argv[2]
        fdin = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
        codes = {'south': BTN_SOUTH, 'dpdown': BTN_DPAD_DOWN, 'east': 0x131}
        while True:
            try:
                data = os.read(fdin, 4096)
            except BlockingIOError:
                time.sleep(0.05)
                continue
            for line in data.decode().splitlines():
                name, _, value = line.partition(' ')
                if name in codes:
                    emit(fd, EV_KEY, codes[name], int(value))
                    sync(fd)
    if action == "dpad":
        tap(fd, BTN_DPAD_DOWN)
    elif action == "south":
        tap(fd, BTN_SOUTH)
    elif action == "a":
        tap(fd, BTN_SOUTH)
    elif action == "pulse":
        time.sleep(2)
        tap(fd, BTN_SOUTH)
    elif action == "hold":
        time.sleep(3)
        emit(fd, EV_KEY, BTN_SOUTH, 1)
        sync(fd)
        time.sleep(0.3)
        emit(fd, EV_KEY, BTN_SOUTH, 0)
        sync(fd)
        time.sleep(57)
    elif action == "stick":
        emit(fd, EV_ABS, ABS_Y, 32767)
        sync(fd)
        time.sleep(0.2)
        emit(fd, EV_ABS, ABS_Y, 0)
        sync(fd)
    fcntl.ioctl(fd, UI_DEV_DESTROY)
    os.close(fd)
