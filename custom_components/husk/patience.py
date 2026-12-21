"""Lengre tålmodighet før Assist bestemmer at du er ferdig med å snakke.

Home Assistant stopper opptaket etter 0,7 sekunder stillhet når talegjenkjenningen
ikke har egen pausedeteksjon (slik som Home Assistant Cloud). Det er for kort når
man tenker seg om midt i en setning. Her byttes pausedetektoren ut med en som
venter lenger, og som også tåler litt lavere stemme før den regner det som stillhet.
"""

from __future__ import annotations

import logging

_LOGGER = logging.getLogger(__name__)
_ORIG = "_husk_orig_segmenter"


def _module():
    from homeassistant.components.assist_pipeline import default_pipeline  # noqa: PLC0415

    return default_pipeline


def async_apply(pause: float) -> None:
    """Bruk minst `pause` sekunder stillhet som slutt på det som sies."""
    try:
        mod = _module()
        orig = getattr(mod, _ORIG, None) or mod.VoiceCommandSegmenter
        setattr(mod, _ORIG, orig)
        if pause <= orig.silence_seconds:
            mod.VoiceCommandSegmenter = orig
            return

        class PatientSegmenter(orig):  # type: ignore[misc, valid-type]
            """Som den vanlige, men venter lenger på at du skal snakke videre."""

            def __post_init__(self) -> None:
                self.silence_seconds = max(self.silence_seconds, pause)
                self.in_command_speech_threshold = min(self.in_command_speech_threshold, 0.4)
                super().__post_init__()

        mod.VoiceCommandSegmenter = PatientSegmenter
    except Exception:  # noqa: BLE001 - tale skal virke selv om dette ikke gjør det
        _LOGGER.warning("Kunne ikke endre pausetiden for tale", exc_info=True)


def async_restore() -> None:
    """Sett tilbake slik Home Assistant hadde det."""
    try:
        mod = _module()
        if orig := getattr(mod, _ORIG, None):
            mod.VoiceCommandSegmenter = orig
    except Exception:  # noqa: BLE001
        _LOGGER.debug("Ingenting å sette tilbake", exc_info=True)
