"""Combine independent observations of the exact same submitted movies."""
from collections import defaultdict
import html
import json
import re
from statistics import median


def label(text):
    if not isinstance(text, str) or not re.fullmatch('[a-z][a-z0-9-]{0,62}', text):
        raise ValueError(f'expected a short lowercase issue key, got {text!r}')
    return text


def rank(data, reviews, aliases):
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

    findings = []
    for key, rows in groups.items():
        # One vote per person, even after merging synonyms or repeated sightings.
        votes = defaultdict(int)
        for row in rows:
            votes[row['reviewer']] = max(votes[row['reviewer']], row['impact'])
        impact = median(votes.values())
        scenes = len({r['view'].split('/')[0] for r in rows})
        support = len(votes)
        rows.sort(key=lambda r: (-r['impact'], r['view'], r['tick'], r['reviewer']))
        findings.append(dict(key=key, impact=impact, scenes=scenes, reviewers=support, evidence=rows))
    findings.sort(key=lambda r: (-r['impact'], -r['reviewers'], -r['scenes'], r['key']))
    return dict(round=data['round'], coverage=names, findings=findings)


def plain(text):
    return re.sub(r'([\\\\`*_[\]()#|])', r'\\\1', html.escape(' '.join(text.split())))


def count(n, noun):
    return f"{n} {noun}" + ("" if n == 1 else "s")


def report(root, reviews, aliases):
    data = json.loads((root / 'round.json').read_text())
    result = rank(data, reviews, aliases)
    lines = ['# Visual review', '', f"Engine `{data['commit'][:9]}` · {count(len(reviews), 'reviewer')}",
             '', 'Median impact first, then independent reviewers, then distinct scenes.',
             '', '## Next three', '']
    for index, item in enumerate(result['findings']):
        if index == 3:
            lines += ['## Remaining findings', '']
        lines += [f"### {index+1}. {item['key'].replace('-', ' ').capitalize()}",
                  f"Impact {item['impact']}/5 · {count(item['reviewers'], 'reviewer')} · {count(item['scenes'], 'scene')}", '']
        for row in item['evidence']:
            view, tick = row['view'], row['tick']
            lines += [f"- [{view} · {tick/60:.2f} s](watch.html#{view}/{tick}) "
                      f"{plain(row['seen'])} {plain(row['expect'])} ({plain(row['reviewer'])})"]
        lines.append('')
    if not result['findings']:
        lines.append('No defects reported.')
    (root / 'findings.md').write_text('\n'.join(lines) + '\n')
    (root / 'ranked.json').write_text(json.dumps(result, indent=2) + '\n')
    # A separate copy of the interface leaves the blind player uncontaminated.
    page = (root / 'watch.html').read_text()
    marker = 'const ranking=/*FINDINGS*/null;'
    encoded = json.dumps(result).replace('<', r'\u003c')
    if marker not in page:
        raise ValueError('rebuild the review player before ranking this round')
    (root / 'ranked.html').write_text(page.replace(marker, 'const ranking=' + encoded + ';', 1))
    print(root / 'ranked.html')
