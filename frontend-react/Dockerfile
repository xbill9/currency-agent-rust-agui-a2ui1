# Build stage
FROM node:20-slim AS build
WORKDIR /app
COPY package.json package-lock.json ./
# @a2ui/react 0.15.0 pulls @a2ui/markdown-it 0.2.2, whose peer range is web_core ^0.14.
RUN npm ci --legacy-peer-deps --ignore-scripts
COPY src/ ./src/
COPY public/ ./public/
COPY next.config.ts tsconfig.json postcss.config.mjs ./
RUN npm run build

# Run stage
FROM node:20-slim
WORKDIR /app
ENV NODE_ENV=production
COPY --from=build /app/package.json ./
COPY --from=build /app/node_modules ./node_modules
COPY --from=build /app/.next ./.next
COPY --from=build /app/public ./public
COPY next.config.ts ./
EXPOSE 8080
# AGENT_URL points the CopilotKit route at the Rust agent.
CMD ["sh", "-c", "npx next start --port ${PORT:-8080}"]
