FROM oven/bun:1

# BUN_INSTALL=/usr/local => `bun add -g` кладёт бинарник в /usr/local/bin (уже в PATH)
ENV BUN_INSTALL=/usr/local

RUN bun add -g vot-cli \
    && apt-get update \
    && apt-get install -y --no-install-recommends python3 ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# yt-dlp нужен vot-cli для свежих YouTube-роликов (обход PuzzleAPI);
# standalone-zipapp поверх python3, без pip.
ADD https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp /usr/local/bin/yt-dlp
RUN chmod +x /usr/local/bin/yt-dlp

WORKDIR /app
COPY server.ts .

ENV PORT=8810
ENV CACHE_DIR=/data/cache
VOLUME /data/cache
EXPOSE 8810

CMD ["bun", "server.ts"]
