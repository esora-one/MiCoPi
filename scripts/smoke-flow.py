"""Exercise the same map through JSONL and MCP without a window or a Paint DLL."""
import argparse
import hashlib
import json
import struct
import xml.etree.ElementTree as ET
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def verify(cli, folder):
    def run(*args, requests=None):
        data = ''.join(json.dumps(item) + '\n' for item in (requests or []))
        reply = subprocess.run(
            [cli, *args, '--plugins', folder / 'plugins', '--config-dir', folder / 'profile'],
            capture_output=True, input=data, encoding='utf-8', timeout=60, cwd=ROOT,
        )
        assert reply.returncode == 0, (reply.stderr[-800:], reply.stdout[-800:])
        return list(map(json.loads, reply.stdout.splitlines()))

    def request(name, **args):
        return dict(action=name, args=args)

    def message(number, method, **params):
        return dict(jsonrpc='2.0', id=number, method=method, params=params)

    def scenario(file):
        return [
            request('canvas.state'),
            request('flow.new', text='Lantern festival'),
            request('flow.node.add', target=1, text='Scenery'),
            request('flow.node.add', target=2, text='川'),
            request('flow.node.add', target=1, text='Storyboard'),
            request('flow.node.move', id=2, target=4, expected_flow_revision=4),
            request('flow.node.rename', id=3, text='橋と川'),
            request('flow.node.collapse', id=4, collapsed=True),
            request('flow.state'),
            request('flow.node.delete', id=2),
            request('flow.undo'),
            request('flow.redo'),
            request('flow.undo'),
            request('flow.layout', layout='free'),
            request('flow.node.position', id=4, x=-320, y=156, branch=True),
            request('flow.node.style', id=4, style=dict(shape='pill', fill='#A3E5D2', bold=True)),
            request('flow.node.collapse', id=4, collapsed=False),
            request('flow.nodes.style', ids=[4, 2], style=dict(stroke='#B93641'), clear=['bold']),
            request('flow.nodes.translate', ids=[2, 3], dx=20, dy=-40),
            request('flow.nodes.arrange', ids=[2, 4, 3], mode='top'),
            request('flow.nodes.arrange', ids=[4, 3, 2], mode='distribute_horizontal_gaps'),
            request('flow.undo'),
            request('flow.state'),
            request('flow.redo'),
            request('flow.state'),
            request('flow.node.collapse', id=4, collapsed=True),
            request('flow.node.position', id=4, x=-320, y=156),
            request('flow.link.add', id=1, target=3),
            request('flow.link.edit', id=1, target=3, label='夜の橋', color='#115588'),
            request('flow.link.remove', id=1, target=3),
            request('flow.undo'),
            request('flow.state'),
            request('flow.save', path=str(file)),
            request('flow.new'),
            request('flow.open', path=str(file)),
            request('flow.export', path=str(file.with_suffix('.png')), scale=2, overwrite=True),
            request('flow.export', path=str(file.with_suffix('.svg')), overwrite=True),
            request('context.read', resources=['workbench.flow']),
            request('flow.state'),
            request('canvas.state'),
        ]

    file = folder / 'festival.micoflow'
    steps = scenario(file)
    script = folder / 'map.jsonl'
    script.write_text(''.join(json.dumps(item) + '\n' for item in steps), encoding='utf-8')
    results = run('run', script)
    assert len(steps) == len(results) and all(row['ok'] for row in results)
    expected = [row['data']['result'] for row in results]
    assert expected[0] == expected[-1]
    assert expected[-3]['resources']['workbench.flow'] == dict(ok=True, value=expected[-2])
    assert [{k: n[k] for k in ('id', 'text', 'parent', 'collapsed')}
            for n in expected[-2]['nodes']] == expected[8]['nodes']
    for key in ['layout', 'link_count', 'links', 'nodes']:
        assert expected[-9][key] == expected[-2][key]
    def check_export(receipt):
        blob = Path(receipt['path']).read_bytes()
        assert len(blob) == receipt['bytes'] and hashlib.sha256(blob).hexdigest() == receipt['sha256']
        assert receipt['node_count'] == 2 and receipt['link_count'] == 0
        assert receipt['flow_revision'] == expected[-2]['flow_revision']
        if receipt['format'] == 'png':
            assert blob[:8] == b'\x89PNG\r\n\x1a\n'
            size = struct.unpack('>II', blob[16:24])
        else:
            root = ET.fromstring(blob)
            assert len(root.findall('.//{*}title')) == 2 and b'#A3E5D2' in blob
            size = int(root.attrib['width']), int(root.attrib['height'])
        assert size == (receipt['width'], receipt['height'])
    for receipt in expected[-5:-3]:
        check_export(receipt)
    assert expected[-5]['width'] == 2 * expected[-4]['width']
    assert expected[-2]['links'] == [{'from': 1, 'to': 3, 'label': '夜の橋', 'color': '#115588'}]
    assert expected[-2]['layout'] == 'free'
    assert expected[9]['node_count'] == expected[11]['node_count'] == 2
    assert expected[10]['node_count'] == expected[12]['node_count'] == 4
    assert not expected[-2]['dirty'] and not expected[-2]['can_undo']
    nodes = json.loads(file.read_text(encoding='utf-8'))['nodes']
    assert nodes == expected[-2]['nodes']
    assert nodes[1]['position'] == dict(x=-320, y=156)
    assert nodes[1]['style']['shape'] == 'pill' and nodes[1]['style']['fill'] == '#A3E5D2'
    assert [(n['id'], n['parent']) for n in nodes] == [(1, None), (4, 1), (2, 4), (3, 2)]
    assert nodes[1]['collapsed'] and nodes[-1]['text'] == '橋と川'
    assert nodes[1]['style']['stroke'] == nodes[2]['style']['stroke'] == '#B93641'
    assert 'bold' not in nodes[1]['style'] and 'style' not in nodes[3]
    undone, arranged = [r for step, r in zip(steps, expected) if step['action'] == 'flow.state'][1:3]
    assert undone['nodes'][2]['position']['x'] == -36
    assert [n['position'] for n in arranged['nodes'][1:]] == [
        dict(x=-320, y=116), dict(x=-46, y=116), dict(x=228, y=116)]
    assert nodes[2]['position'] == arranged['nodes'][2]['position']
    original = file.read_bytes()
    # Use the same path again so every response field, including path, can be compared.
    file.rename(folder / 'jsonl.micoflow')
    requests = [
        message(1, 'initialize', protocolVersion='2025-11-25', capabilities={},
                clientInfo=dict(name='flow-smoke', version='1')),
        dict(jsonrpc='2.0', method='notifications/initialized'),
        message(2, 'tools/list'),
    ]
    requests += [message(i, 'tools/call', name=step['action'], arguments=step['args'])
                 for i, step in enumerate(steps, 3)]
    replies = {row['id']: row['result'] for row in run('mcp', requests=requests)}
    tools = {t['name']: t for t in replies[2]['tools']}
    assert 'flow.import' in tools and all(step['action'] in tools for step in steps)
    assert tools['flow.node.move']['inputSchema']['properties']['placement']['enum'] == [
        'child', 'before', 'after']
    assert 'tidy_row' in tools['flow.nodes.arrange']['inputSchema']['properties']['mode']['enum']
    assert tools['flow.nodes.style']['inputSchema']['properties']['ids']['maxItems'] == 1024
    actual = []
    for i, step in enumerate(steps, 3):
        reply = replies[i]
        assert not reply.get('isError'), (step, reply)
        actual.append((reply.get('structuredContent') or json.loads(reply['content'][0]['text']))['result'])
    assert actual[0] == actual[-1]
    assert actual[1:-1] == expected[1:-1] and file.read_bytes() == original
    for receipt in actual[-5:-3]:
        check_export(receipt)
    print('Flow JSONL and MCP agree on edits, history, file bytes, reopen and PNG/SVG. Paint unchanged.')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--cli', type=Path, default=ROOT / 'target/release/micopi-cli.exe')
    output = ROOT / 'target/test-output'
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output, prefix='flow-smoke-') as name:
        verify(parser.parse_args().cli.resolve(), Path(name))
