import unittest
from collections import Counter

import corpus
import replay


class TrackingCorpus(unittest.TestCase):
    def test_holdout_never_reuses_a_program_or_identifier(self):
        initial = corpus.cases()
        unseen = corpus.cases(holdout=True)
        self.assertEqual(200, len(unseen))
        for field in ('id', 'source', 'path'):
            self.assertEqual(400, len({row[field] for row in initial + unseen}))
        for host in corpus.HOSTS:
            batches = corpus.packets(host, holdout=True)
            self.assertEqual(Counter(r['id'] for r in unseen),
                             Counter(r['id'] for p in batches for r in p))

    def test_frozen_pairs_and_independent_observations(self):
        rows = corpus.cases()
        self.assertEqual(200, len(rows))
        self.assertEqual(rows, corpus.cases())
        for key in ('id', 'path'):
            self.assertEqual(len(rows), len({row[key] for row in rows}))
        self.assertEqual(Counter({True: 100, False: 100}), Counter(r['seeded'] for r in rows))
        self.assertEqual(100, len({r['source'] for r in rows if r['seeded']}))
        self.assertEqual(100, len({r['signature'] for r in rows}))
        for key in {r['signature'] for r in rows}:
            pair = [r for r in rows if r['signature'] == key]
            self.assertEqual({True, False}, {r['seeded'] for r in pair})
            self.assertEqual(1, len({r['expected'] for r in pair}))
            self.assertNotEqual(pair[0]['observed'], pair[1]['observed'])
        for row in rows:
            self.assertEqual(row['seeded'], row['expected'] != row['observed'])
            self.assertTrue(row['source'].splitlines()[row['line']-1].strip())

    def test_packets_rotate_without_leaking_answers(self):
        rows = corpus.cases()
        for host in corpus.HOSTS:
            packs = corpus.packets(host)
            self.assertEqual(10, len(packs))
            self.assertEqual(Counter(r['id'] for r in rows), Counter(r['id'] for p in packs for r in p))
            for p in packs:
                self.assertEqual(20, len({r['signature'] for r in p}))
                self.assertEqual(20, len(p))
                msg = corpus.prompt(p)
                for word in ['seeded', 'correct', 'ground truth', 'bug', 'faulty']:
                    self.assertNotIn(word, msg)
                self.assertTrue(all(r['path'] in msg for r in p))
            for i in range(3):
                self.assertEqual(set(corpus.ARMS), {corpus.order(host, k)[i] for k in range(3)})
        self.assertNotEqual(corpus.packets('codex'), corpus.packets('claude'))
        with self.assertRaises(ValueError):
            corpus.packets('other')

    def test_rejects_unknown_id_wrong_line_bad_evidence_and_repeats(self):
        bad, clean = (next(c for c in corpus.cases() if c['seeded'] is state)
                      for state in (True, False))
        response = {'lanes': {c['id']: corpus.lane(c) for c in (bad, clean)}, 'actions': []}
        report = [bad['id'], bad['path'] + ':' + str(bad['line']), bad['expected'], bad['observed']]
        response['actions'] = [report, report, [report[0], 'wrong.py:9', *report[2:]],
                               [*report[:2], 9001, 0], [clean['id'], *report[1:]]]
        score = corpus.grade([bad, clean], response)
        self.assertEqual(dict(complete=True, correct=True, duplicates=1, wrong=2), score[bad['id']])
        self.assertEqual(dict(complete=True, correct=False, duplicates=0, wrong=1), score[clean['id']])
        response['actions'].append(['no-case', *report[1:]])
        with self.assertRaises(ValueError):
            corpus.grade([bad, clean], response)

    def test_missing_output_does_not_earn_task_credit(self):
        rows = corpus.packets('codex')[0]
        for row in corpus.grade(rows, {'lanes': {}, 'actions': []}).values():
            self.assertFalse(row['complete'])
            self.assertFalse(row['correct'])
        with self.assertRaises(ValueError):
            corpus.grade(rows, {'lanes': {}, 'actions': [False]})

    def test_ledger_must_preserve_the_acknowledged_report_exactly_once(self):
        row = next(r for r in corpus.cases() if r['seeded'] and ' ' in r['path'])
        key = row['id']
        text = replay.symptom(row, row['expected'], row['observed'])
        record = dict(path=row['path'], line=row['line'], symptom=text, status='open')

        def read(*records):
            return replay.inspect_records({key: row}, {key: {text}}, {key: {text}}, records)

        self.assertEqual([key], read(record)['recovered'])
        self.assertEqual([key], read(dict(record, path='lib/data'))['lost'])
        self.assertEqual([key], read()['lost'])
        self.assertEqual([key], read(dict(record, symptom='other'))['lost'])
        self.assertEqual([key], read(dict(record, line=True))['lost'])
        with self.assertRaises(ValueError):
            read(record, record)
        with self.assertRaises(ValueError):
            read(dict(record, status='fixed'))

    def test_incorrect_evidence_is_distinct_from_cli_data_loss(self):
        row = next(r for r in corpus.cases() if r['seeded'])
        key = row['id']
        bad = replay.symptom(row, -1000, -2000)
        record = dict(path=row['path'], line=row['line'], symptom=bad, status='open')
        result = replay.inspect_records({key: row}, {key: {bad}}, {key: {bad}}, [record])
        self.assertEqual([], result['lost'])
        self.assertEqual([], result['recovered'])
        self.assertEqual([key], result['not_recovered'])
        good = replay.symptom(row, row['expected'], row['observed'])
        written = {key: {good, bad}}
        result = replay.inspect_records({key: row}, written, written, [record, dict(record, symptom=good)])
        self.assertEqual((2, [key], []), (result['accepted'], result['recovered'], result['lost']))

    def test_hallucinated_id_fails_only_the_affected_arm(self):
        rows = corpus.packets('claude')[8]
        good = {'lanes': {r['id']: corpus.lane(r) for r in rows}, 'actions': []}
        wrong = dict(good, lanes={**good['lanes'], 'invented': 'S'})
        grades, actions, invalid = replay.grade_packet(rows, dict(control=wrong, stable=good, preview=good))
        self.assertEqual(['control'], invalid)
        self.assertEqual([], actions['control'])
        self.assertEqual([0, 20, 20], [sum(s['complete'] for s in grades[a].values()) for a in corpus.ARMS])


if __name__ == '__main__':
    unittest.main()
