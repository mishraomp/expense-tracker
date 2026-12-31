# Build
FROM rust:1.101-slim-trixie AS build

# Copy, build release binary; see .dockerignore for exclusions
WORKDIR /app
COPY . ./
# The cache mounts keep crates and compiled dependencies between builds. touch makes cargo
# rebuild this crate even if a copied file is older than the cached build.
RUN --mount=type=cache,id=expense-tracker-mcp-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=expense-tracker-mcp-target,target=/app/target,sharing=locked \
    find src -type f -exec touch {} + && \
    cargo build --release --locked && cp target/release/expense-tracker-mcp /expense-tracker-mcp

# Deploy using minimal Distroless image
FROM gcr.io/distroless/cc-debian13:nonroot
ENV NODE_ENV=production

WORKDIR /app
COPY --from=build /expense-tracker-mcp /app/expense-tracker-mcp

# Boilerplate, not used in OpenShift/Kubernetes
EXPOSE 3400

# Nonroot user. The image has no shell, so the program has its own health check:
# HEALTHCHECK in compose is ["CMD", "/app/expense-tracker-mcp", "healthcheck"]
USER nonroot
ENTRYPOINT ["/app/expense-tracker-mcp"]
CMD ["http"]
