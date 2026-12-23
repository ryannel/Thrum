"""Combine independent observations of the exact same submitted movies."""
from collections import defaultdict
import html
import os
from pathlib import Path
import tempfile
from urllib.parse import quote
import json
import re
from statistics import median


def label(text):
    if not isinstance(text, str) or not re.fullmatch('[a-z][a-z0-9-]{0,62}', text):
        raise ValueError(f'expected a short lowercase issue key, got {text!r}')
    return text


def rank(data, reviews, aliases, fixtures=None):
    visits = {f"{s['id']}/{target}": s for s in data['shots'] for target in s['views']}
    names, groups = {}, defaultdict(list)
    for review in reviews:
        name = review['reviewer'].strip()
        if not name or name.casefold() in names:
            raise ValueError('each reviewer must have a distinct name')
        if review['round'] != data['round']:
            raise ValueError('review belongs to another round')
        watched = set(review['watched'])
        if watched - visits.keys() or {visits[w]['id'] for w in watched} != {s['id'] for s in data['shots']}:
            raise ValueError(f'{name} must review every scene on at least one device')
        names[name.casefold()] = sorted(watched)
        for issue in review['issues']:
            visit, tick, impact = issue['view'], issue['tick'], issue['impact']
            if visit not in watched:
                raise ValueError(f'{name} did not review {visit}')
            if (type(tick) is not int or tick % (60 // data['fps'])
                    or not 0 <= tick <= visits[visit]['seconds']*60):
                raise ValueError(f'{visit} has no submitted tick {tick}')
            if type(impact) is not int or not 1 <= impact <= 5:
                raise ValueError('impact must be 1 through 5')
            if not all(isinstance(issue[k], str) and issue[k].strip() for k in ('seen', 'expect')):
                raise ValueError('describe what happened and what should happen')
            key = label(issue['key'])
            groups[label(aliases.get(key, key))].append(dict(issue, reviewer=name))

    if fixtures is None:
        fixtures = {}
    if not isinstance(fixtures, dict) or any(
        key not in groups or not isinstance(reason, str) or not reason.strip()
        for key, reason in fixtures.items()
    ):
        raise ValueError('each fixture note needs a grouped issue key and an explanation')
    findings = []
    separate = []
    for key, rows in groups.items():
        # One vote per person, even after merging synonyms or repeated sightings.
        votes = defaultdict(int)
        for row in rows:
            votes[row['reviewer']] = max(votes[row['reviewer']], row['impact'])
        impact = median(votes.values())
        scenes = len({r['view'].split('/')[0] for r in rows})
        support = len(votes)
        rows.sort(key=lambda r: (-r['impact'], r['view'], r['tick'], r['reviewer']))
        item = dict(key=key, impact=impact, scenes=scenes, reviewers=support, evidence=rows)
        if key in fixtures:
            separate.append(dict(item, reason=fixtures[key]))
        else:
            findings.append(item)
    def priority(item):
        release = any(visits[e['view']].get('release') for e in item['evidence'])
        return -item['impact'], -item['reviewers'], -item['scenes'], not release, item['key']

    findings.sort(key=priority)
    return dict(round=data['round'], coverage=names, findings=findings,
                fixtures=sorted(separate, key=lambda row: row['key']))


def plain(text):
    return re.sub(r'([\\\\`*_[\]()#|])', r'\\\1', html.escape(' '.join(text.split())))


def count(n, noun):
    return f"{n} {noun}" + ("" if n == 1 else "s")


def evidence_lines(data, result, prefix=''):
    level = '###' if prefix else '##'
    routes = {s['id']: s['passage'] for s in data['shots']}
    lines = [level + ' Next three', '']
    if not result['findings']:
        lines += ['No engine defects reported.', '']
    for index, item in enumerate(result['findings'] + result['fixtures']):
        fixture = 'reason' in item
        if fixture and index == len(result['findings']):
            lines += [level + ' Fixture observations', '']
        elif not fixture and index == 3:
            lines += [level + ' Remaining findings', '']
        number = '' if fixture else f'{index+1}. '
        lines += [f"{level}# {number}{item['key'].replace('-', ' ').capitalize()}",
                  f"Impact {item['impact']:g}/5 · {count(item['reviewers'], 'reviewer')} · {count(item['scenes'], 'scene')}", '']
        if fixture:
            lines += [plain(item['reason']), '']
        for row in item['evidence']:
            view, tick = row['view'], row['tick']
            route = routes[view.split('/')[0]]
            lines += [f"- [{view} · {tick/60:.2f} s · tick {tick}]({prefix}watch.html#{view}/{tick}) "
                      f"on `{route}` · {plain(row['reviewer'])} · {row['impact']}/5",
                      f"  {plain(row['seen'])} **Recheck** — {plain(row['expect'])}"]
        lines.append('')
    return lines


def report(root, reviews, aliases, *, shared=False):
    data = json.loads((root / 'round.json').read_text())
    notes = root / 'fixture-notes.json'
    fixtures = json.loads(notes.read_bytes()) if notes.exists() else {}
    if not isinstance(fixtures, dict):
        raise ValueError('expected a dictionary of fixture notes')
    result = rank(data, reviews, aliases, fixtures)
    lines = ['# Visual review', '', f"Engine `{data['commit'][:9]}` · {count(len(reviews), 'reviewer')}",
             '', 'Median impact first, then independent reviewers, then distinct scenes. Release scenes break ties.',
             '']
    lines += evidence_lines(data, result)
    # A separate copy of the interface leaves the blind player uncontaminated.
    page = (root / 'watch.html').read_text()
    marker = 'const ranking=/*FINDINGS*/null;'
    encoded = json.dumps(result).replace('<', r'\u003c')
    if marker not in page:
        raise ValueError('rebuild the review player before ranking this round')
    if shared:
        update_history(root, data, result)
    (root / 'findings.md').write_text('\n'.join(lines) + '\n')
    (root / 'ranked.json').write_text(json.dumps(result, indent=2) + '\n')
    (root / 'ranked.html').write_text(page.replace(marker, 'const ranking=' + encoded + ';', 1))
    print(root / 'ranked.html')


def shared_report(root, aliases=None):
    """Discover ballots under the lock so two reviewers cannot publish stale subsets."""
    with (root.parent / '.findings.lock').open('a+b') as lock:
        if os.name == 'nt':
            import msvcrt
            lock.seek(0)
            msvcrt.locking(lock.fileno(), msvcrt.LK_LOCK, 1)
        else:
            import fcntl
            fcntl.flock(lock, fcntl.LOCK_EX)
        reviews = [json.loads(p.read_bytes()) for p in sorted(root.glob('review-*.json'))]
        if not reviews:
            raise ValueError(f'no review-*.json in {root}')
        mapping = aliases or root / 'aliases.json'
        keys = json.loads(mapping.read_bytes()) if aliases or mapping.exists() else {}
        report(root, reviews, keys, shared=True)


def update_history(root, data, result):
    """Replace just this round. Older rounds survive retirement of their recordings."""
    path = root.parent / 'FINDINGS.md'
    history = path.read_text(encoding='utf-8') if path.exists() else (
        '# Visual battery findings\n\n'
        'Each round ranks independent reviews of the same recordings. Follow a time link '
        'and loop two seconds to reproduce the symptom. B switches backend at the same tick.\n\n'
        'Contribute through `rank --shared`. Keep review files in the round directory.\n\n')
    name = quote(root.name, safe='')
    start = f'<!-- round {name} -->\n'
    end = f'<!-- end {name} -->\n'
    before, found, rest = history.partition(start)
    if found:
        prior, closed, after = rest.partition(end)
        if not closed or start in after or start in prior:
            raise ValueError(f'check round markers in {path}')
        previous = json.loads(prior.splitlines()[0].removeprefix('<!-- ').removesuffix(' -->'))
        if previous['round'] != data['round']:
            raise ValueError('use a fresh directory for a different round')
        if set(previous['reviewers']) - result['coverage'].keys():
            raise ValueError('restore missing reviews before updating this round')
    else:
        after = ''
    # Keep the review guard out of rendered prose. Escape user text in the comment.
    guard = json.dumps(dict(round=data['round'], reviewers=sorted(result['coverage'])))
    guard = guard.replace('-', r'\u002d').replace('<', r'\u003c').replace('>', r'\u003e')
    width, height = data['extent']
    section = [f'<!-- {guard} -->', f"## [Round {plain(root.name)}]({name}/ranked.html)", '',
               f"`{data['commit']}` · {data['quality']} · {width} × {height} · {data['fps']} fps · "
               f"{count(len(result['coverage']), 'reviewer')}", '']
    section += evidence_lines(data, result, name + '/')
    text = before + start + '\n'.join(section) + '\n' + end + after
    with tempfile.TemporaryDirectory(dir=root.parent) as temp:
        draft = Path(temp) / path.name
        draft.write_text(text, encoding='utf-8')
        draft.replace(path)
    print(path)
