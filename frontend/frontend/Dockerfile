FROM node:20-slim
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci
COPY . .
RUN npm run build
ENV NODE_ENV=production
EXPOSE 8080
# vite preview serves ../dist and proxies /agent to $AGENT_URL.
CMD ["sh", "-c", "npx vite preview --host 0.0.0.0 --port ${PORT:-8080} --strictPort"]
