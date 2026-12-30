# Build
FROM rust:1.101-slim-trixie AS build

# Copy, build release binary; see .dockerignore for exclusions
WORKDIR /app
COPY . ./
RUN cargo build --release --locked && cp target/release/expense-tracker-mcp /expense-tracker-mcp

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
