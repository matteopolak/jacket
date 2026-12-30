"""A stand-in for `toolkit.github.get` that lists a workflow run's jobs page by page, as GitHub's API does."""

from urllib.parse import parse_qs, urlsplit

__all__ = ["paged"]


def paged(jobs: list[dict], asked: list[str] | None = None):
    """A `get` that answers `/repos/.../jobs?per_page=N&page=K` with that page of `jobs`; the paths go to `asked`."""

    def answer(path: str) -> dict:
        if asked is not None:
            asked.append(path)
        query = parse_qs(urlsplit(path).query)
        size, page = int(query["per_page"][0]), int(query["page"][0])
        return {"total_count": len(jobs), "jobs": jobs[(page - 1) * size:page * size]}

    return answer
