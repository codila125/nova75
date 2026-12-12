"""Helpers for the command-line tools: turn library errors into clean messages."""
import argparse
import functools
import sys

from .device import Nova75Error


def entry(main):
    """Decorator for console entry points: Nova75Error -> 'error: ...' and exit 1; Ctrl-C -> exit 130."""
    @functools.wraps(main)
    def wrapper():
        try:
            main()
        except KeyboardInterrupt:
            sys.exit(130)
        except Nova75Error as e:
            sys.exit(f"error: {e}")
    return wrapper


def parse_color(s):
    """'ff8800' or '#ff8800' -> (255, 136, 0)."""
    s = s.lstrip("#")
    try:
        if len(s) != 6:
            raise ValueError
        return tuple(bytes.fromhex(s))
    except ValueError:
        raise argparse.ArgumentTypeError(f"bad colour {s!r}; use RRGGBB hex, e.g. ff8800") from None
