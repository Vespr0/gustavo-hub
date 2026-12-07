.PHONY: fmt fmt-check clippy test check run develop deploy

fmt:
	cargo fmt

fmt-check:
	cargo fmt --check

clippy:
	cargo clippy --all-targets -- -D warnings

test:
	cargo test

check: fmt-check clippy test

run:
	cargo run

develop:
	./scripts/develop.sh

deploy:
	./scripts/deploy.sh
