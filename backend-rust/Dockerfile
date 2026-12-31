# Build the frontend. "frontend" is a second build context, set in compose.yml.
FROM node:26-slim AS static
WORKDIR /app
ARG VITE_API_URL=/api/v1
ENV VITE_API_URL=$VITE_API_URL
COPY --from=frontend package.json package-lock.json ./
RUN npm ci --ignore-scripts --no-update-notifier
COPY --from=frontend index.html vite.config.ts tsconfig.json tsconfig.app.json tsconfig.node.json ./
COPY --from=frontend public ./public
COPY --from=frontend src ./src
RUN npm run build

# Build
FROM rust:1.101-slim-trixie AS build

# Copy, build release binary; see .dockerignore for exclusions
WORKDIR /app
COPY . ./
# The cache mounts keep crates and compiled dependencies between builds. touch makes cargo
# rebuild this crate even if a copied file is older than the cached build.
RUN --mount=type=cache,id=expense-tracker-api-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=expense-tracker-api-target,target=/app/target,sharing=locked \
    find src -type f -exec touch {} + && \
    cargo build --release --locked && cp target/release/expense-tracker-api /expense-tracker-api && mkdir -p /uploads

# Deploy using minimal Distroless image
FROM gcr.io/distroless/cc-debian13:nonroot
ENV NODE_ENV=production
# Buffers of 1 MB or more go back to the system when freed. Without this, glibc keeps the 16-19 MB
# buffers of the password check and of scrypt, and the API grows to the memory limit
ENV MALLOC_MMAP_THRESHOLD_=1048576

WORKDIR /app
COPY --from=build /expense-tracker-api /app/expense-tracker-api
# The frontend, served by the same program when NODE_ENV is production
COPY --from=static /app/dist ./dist/public
COPY --from=build --chown=nonroot:nonroot /uploads ./uploads

# Boilerplate, not used in OpenShift/Kubernetes
EXPOSE 3000

# Nonroot user. The image has no shell, so the program has its own health check:
# HEALTHCHECK in compose is ["CMD", "/app/expense-tracker-api", "healthcheck"]
USER nonroot
ENTRYPOINT ["/app/expense-tracker-api"]
