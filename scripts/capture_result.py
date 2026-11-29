"""An incomplete engine interval cannot judge the captured build."""


class CaptureUnjudged(ValueError):
    """Propagate a declared incomplete capture, without accepting its output."""

    exit_code = 75


def reported_incomplete_condition(report, field):
    """Return the explanation needed to substantiate a capture retry."""
    condition = report.get(field)
    if report.get('could_not_judge') is True and isinstance(condition, str):
        return condition.strip()
    return ''
