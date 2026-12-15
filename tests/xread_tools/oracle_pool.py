"""Schedule file inspections in frame order. Row lists belong to the caller."""
import argparse
from collections import deque
from concurrent.futures import Future, ProcessPoolExecutor
import multiprocessing


def positive_jobs(text):
    value = int(text)
    if value < 1:
        raise argparse.ArgumentTypeError('--jobs must be at least 1')
    return value


def invalid_receipt(error):
    return dict(status='invalid-oracle', reason=str(error), labels=[], mapped=[])


def inspect_file(lane, file, coverage, classify, coverage_row):
    import frame_labeller
    try:
        from java_inspection import bind
        return bind(frame_labeller.inspect(lane, file, coverage, classify, coverage_row=coverage_row), lane, file, classify)
    except (ValueError, OSError, KeyError) as error:
        return invalid_receipt(error)


def ordered_parallel(inspections, jobs, worker=inspect_file):
    if jobs < 1:
        raise ValueError('--jobs must be at least 1')
    pending = deque()

    def oldest():
        rows, receipt = pending.popleft()
        return rows, receipt.result() if isinstance(receipt, Future) else receipt

    with ProcessPoolExecutor(max_workers=jobs, mp_context=multiprocessing.get_context('spawn')) as pool:
        def submit(lane, file, coverage, classify, coverage_row):
            # Preserve absent fields. inspect may refuse earlier or never read them (Java).
            scope = {k: lane[k] for k in ('lane', 'root') if k in lane}
            compiler = {'compiler': coverage['compiler']} if 'compiler' in coverage else {}
            return pool.submit(worker, scope, file, compiler, classify, coverage_row)

        for entry in inspections(submit):
            pending.append(entry)
            if len(pending) == 2 * jobs:
                yield oldest()
        while pending:
            yield oldest()
