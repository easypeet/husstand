"""Kjører integrasjonen mot det ekte Husk-programmet."""

import asyncio
import os
from pathlib import Path
import socket
import subprocess
import sys

import aiohttp
import pytest
from pytest_homeassistant_custom_component.common import MockConfigEntry

ROOT = Path(__file__).parent.parent
sys.path.insert(0, str(ROOT))
for name in [m for m in sys.modules if m.split(".")[0] == "custom_components"]:
    del sys.modules[name]
import custom_components  # noqa: E402

custom_components.__path__ = [str(ROOT / "custom_components")]
TOKEN = "t" * 32


@pytest.fixture(autouse=True)
def _custom(enable_custom_integrations, socket_enabled):
    return


@pytest.fixture
async def husk(tmp_path, socket_enabled):
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
    env = {**os.environ, "HUSK_DB": str(tmp_path / "h.db"), "HUSK_PORT": str(port), "HUSK_TOKEN": TOKEN}
    p = subprocess.Popen([ROOT / "husk/target/release/husk"], env=env, stdout=subprocess.DEVNULL)
    url = f"http://127.0.0.1:{port}"
    async with aiohttp.ClientSession() as c:
        for _ in range(100):
            try:
                async with c.get(url + "/health"):
                    break
            except aiohttp.ClientError:
                await asyncio.sleep(0.05)
    yield url
    p.terminate()
    p.wait(5)


@pytest.fixture
async def entry(hass, husk, tmp_path, monkeypatch):
    from homeassistant.setup import async_setup_component

    hass.config.config_dir = str(tmp_path)
    (tmp_path / "configuration.yaml").write_text("")
    hass.config.language = "nb"
    for c in ("homeassistant", "conversation", "todo"):
        assert await async_setup_component(hass, c, {}), c
    e = MockConfigEntry(domain="husk", data={"url": husk, "token": TOKEN})
    e.add_to_hass(hass)
    assert await hass.config_entries.async_setup(e.entry_id)
    await hass.async_block_till_done()
    return e
