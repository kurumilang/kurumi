"""Read-only identity checks before replacing guild commands in the test harness."""
import http.client
import json
import os
import sys


def check(get, guild, operator, application):
    if get("/oauth2/applications/@me")["id"] != application:
        return False
    guilds = get("/users/@me/guilds?limit=2")
    if [item["id"] for item in guilds] != [guild]:
        return False
    member = get(f"/guilds/{guild}/members/{operator}")["user"]
    if member["id"] != operator or member.get("bot", False):
        return False
    commands = get(f"/applications/{application}/guilds/{guild}/commands")
    return commands == []


def request(path):
    # Fixed origin, direct TLS, no redirect handling or HTTP debug logging.
    conn = http.client.HTTPSConnection("discord.com", timeout=10)
    try:
        conn.request("GET", "/api/v10" + path, headers={
            "Authorization": "Bot " + os.environ["DISCORD_TOKEN"],
            "User-Agent": "DiscordBot (https://github.com/kurumilang/kurumi, 0.1)",
        })
        response = conn.getresponse()
        if response.status != 200:
            raise ValueError()
        return json.loads(response.read(1048576))
    finally:
        conn.close()


if __name__ == "__main__":
    try:
        accepted = check(request, *sys.argv[1:])
    except Exception:
        accepted = False
    if not accepted:
        sys.exit("Preflight failed. Check application, single guild, operator and empty command list.")
