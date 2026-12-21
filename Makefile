.PHONY: help install lint test cov build demo doctor clean

help:
	@echo "All_Crawler dev targets"
	@echo "  make install   Install package with dev + browser extras (uv sync)"
	@echo "  make lint      Run ruff"
	@echo "  make test      Run the offline pytest suite"
	@echo "  make cov       Run tests with coverage gate (>= 90%)"
	@echo "  make build     Build wheel + sdist"
	@echo "  make demo      Offline parser demo from bundled fixtures"
	@echo "  make doctor    Check Chrome / credentials readiness (no secrets printed)"
	@echo "  make clean     Remove build and cache artifacts"

install:
	uv sync --extra dev --extra browser

lint:
	uv run ruff check .

test:
	uv run pytest

cov:
	uv run pytest --cov=all_crawler --cov-report=term-missing --cov-fail-under=90

build:
	uv build

demo:
	uv run all-crawler demo

doctor:
	uv run all-crawler doctor

clean:
	rm -rf dist build .pytest_cache .ruff_cache .coverage htmlcov *.egg-info
