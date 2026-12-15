"""Klient for Husk sitt REST-API."""

from __future__ import annotations

from typing import Any
from urllib.parse import quote

import aiohttp

from homeassistant.core import Context, HomeAssistant
from homeassistant.exceptions import HomeAssistantError


class HuskError(HomeAssistantError):
    """Husk svarte med en feil, eller svarte ikke."""


class HuskAuthError(HuskError):
    """Token ble avvist."""


class HuskApi:
    """Snakker med Husk. Hvert kall kan gjøres på vegne av en Home Assistant-bruker."""

    def __init__(self, hass: HomeAssistant, session: aiohttp.ClientSession, url: str, token: str) -> None:
        self._hass = hass
        self._session = session
        self._url = url.rstrip("/")
        self._token = token

    async def call(
        self,
        method: str,
        path: str,
        body: dict[str, Any] | None = None,
        *,
        user_id: str | None = None,
        params: dict[str, str] | None = None,
    ) -> Any:
        """Gjør et kall og returner JSON."""
        headers = {"Authorization": f"Bearer {self._token}"}
        if user_id and (user := await self._hass.auth.async_get_user(user_id)) and not user.system_generated:
            headers["X-Husk-User"] = user.id
            headers["X-Husk-User-Name"] = quote(user.name or "")
        try:
            async with self._session.request(
                method,
                f"{self._url}/api/{path}",
                json=body,
                params=params,
                headers=headers,
                timeout=aiohttp.ClientTimeout(total=10),
            ) as resp:
                if resp.status == 401:
                    raise HuskAuthError("Husk godtok ikke tokenet")
                try:
                    data = await resp.json()
                except (aiohttp.ContentTypeError, ValueError):
                    data = {}
                if resp.status >= 400:
                    raise HuskError(data.get("error") or f"Husk svarte med feil {resp.status}")
                return data
        except (aiohttp.ClientError, TimeoutError) as err:
            raise HuskError("Får ikke kontakt med Husk") from err


def user_of(context: Context | None) -> str | None:
    """Brukeren bak en handling, om den er kjent."""
    return context.user_id if context else None
