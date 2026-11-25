import React, {
  createContext,
  useContext,
  useEffect,
  useRef,
  useState,
} from 'react';
import { ApiError, apiClient, unwrap } from '../api/client';
import type { Deck as ApiDeck } from '../api/types';
import { Icon } from '../component/Icon';
import {
  Panel,
  Group,
  Separator,
  usePanelRef,
  PanelImperativeHandle,
} from 'react-resizable-panels';
import { NodeRendererProps, Tree } from 'react-arborist';
import { createPortal } from 'react-dom';
import {
  DndProvider,
  useDrag,
  useDragDropManager,
  useDragLayer,
  useDrop,
} from 'react-dnd';
import { getEmptyImage, HTML5Backend } from 'react-dnd-html5-backend';

interface DeckContextType {
  toggleTree: () => void;
  isTreeCollapsed: boolean;
}

const DeckContext = createContext<DeckContextType | null>(null);

export function Deck() {
  return (
    <DndProvider backend={HTML5Backend}>
      <DeckLayout />
    </DndProvider>
  );
}

function DeckLayout() {
  const treeRef = usePanelRef();
  const [isTreeCollapsed, setIsTreeCollapsed] = useState(false);
  const [result, setResult] = useState<DeckNodeTree | Error | null>(null);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    const controller = new AbortController();

    async function loadDecks() {
      try {
        const decks = await unwrap(
          apiClient.GET('/deck/list', { signal: controller.signal }),
        );
        if (!controller.signal.aborted) {
          setResult(DeckNodeTree.buildTree(decks));
        }
      } catch (error) {
        if (!controller.signal.aborted) {
          setResult(
            error instanceof ApiError ? error : new Error('无法获取牌组列表'),
          );
        }
      }
    }

    void loadDecks();
    return () => controller.abort();
  }, [attempt]);

  const [selectedId, setSelectedId] = useState<number | null>(null);
  // 页面其余区域接住无效投放，避免 HTML5 后端走原生退回动画。
  const [, fallbackDropRef] = useDrop({ accept: DECK_DRAG_TYPE });
  const groupRef = React.useCallback(
    (element: HTMLDivElement | null) => {
      fallbackDropRef(element);
    },
    [fallbackDropRef],
  );

  const deckContextValue: DeckContextType = {
    isTreeCollapsed,
    toggleTree: () => {
      if (treeRef.current?.isCollapsed()) {
        treeRef.current.expand();
      } else {
        treeRef.current?.collapse();
      }
    },
  };
  const tree = result instanceof DeckNodeTree ? result : undefined;
  const selected = selectedId === null ? undefined : tree?.getNode(selectedId);
  const parentId = selected?.data.parent_id;

  return (
    <DeckContext.Provider value={deckContextValue}>
      <Group className="h-full" elementRef={groupRef}>
        <DeckTree
          treeRef={treeRef}
          onCollapsedChange={setIsTreeCollapsed}
          result={result}
          onRetry={() => {
            setResult(null);
            setAttempt((value) => value + 1);
          }}
          onMove={setResult}
          onSelect={setSelectedId}
        />
        <Separator
          className={` ${!isTreeCollapsed ? 'border-r' : 'border-0'}  border-white/8`}
        />
        <DeckContent
          selected={selected}
          parentName={
            parentId == null ? undefined : tree?.getNode(parentId)?.data.name
          }
        />
      </Group>
    </DeckContext.Provider>
  );
}
function DeckTree({
  treeRef,
  onCollapsedChange,
  result,
  onRetry,
  onMove,
  onSelect,
}: {
  treeRef: React.RefObject<PanelImperativeHandle | null>;
  onCollapsedChange: (collapsed: boolean) => void;
  result: DeckNodeTree | Error | null;
  onRetry: () => void;
  onMove: (tree: DeckNodeTree) => void;
  onSelect: (id: number | null) => void;
}) {
  return (
    <Panel
      id="deck-tree"
      defaultSize={260}
      groupResizeBehavior="preserve-pixel-size"
      panelRef={treeRef}
      collapsible
      onResize={({ inPixels }) => onCollapsedChange(inPixels === 0)}
    >
      <div className="flex h-full min-w-0 flex-col bg-white/[0.015]">
        <div className="flex h-11 shrink-0 items-center gap-2 border-b border-white/5 px-4">
          <Icon className="size-4 text-zinc-500">
            <rect x="4" y="7" width="16" height="14" rx="2" />
            <path d="M7 4h10M10 1h4" />
          </Icon>
          <span className="text-xs font-medium tracking-wide text-zinc-300">
            牌组
          </span>
          {result instanceof DeckNodeTree && (
            <span className="ml-auto rounded bg-white/5 px-1.5 py-0.5 text-[10px] tabular-nums text-zinc-500">
              {result.root.length}
            </span>
          )}
        </div>
        <div className="min-h-0 flex-1 px-1.5 pt-2">
          {result === null ? (
            <p role="status" className="px-2 text-xs text-zinc-400">
              正在加载牌组…
            </p>
          ) : result instanceof Error ? (
            <div className="space-y-2 px-2 text-xs text-zinc-400">
              <p role="alert">{result.message}</p>
              <button
                type="button"
                className="rounded bg-white/5 px-2 py-1 hover:bg-white/10"
                onClick={onRetry}
              >
                重试
              </button>
            </div>
          ) : result.root.length === 0 ? (
            <p role="status" className="px-2 text-xs text-zinc-400">
              暂无牌组
            </p>
          ) : (
            <DeckTreeView
              deckNodeTree={result}
              onMove={onMove}
              onSelect={onSelect}
            />
          )}
        </div>
      </div>
    </Panel>
  );
}

const DECK_DRAG_TYPE = 'hypranki/deck';
type DraggedDeck = { id: number; name: string; folder: boolean };

const DeckDragContext = createContext<{
  moving: boolean;
  canMove: (id: number, parentId: number | null) => boolean;
  move: (id: number, parentId: number | null) => Promise<void>;
} | null>(null);

function useDeckDrop(parentId: number | null, enabled = true) {
  const drag = useContext(DeckDragContext);
  return useDrop<DraggedDeck, void, { isDropTarget: boolean }>({
    accept: DECK_DRAG_TYPE,
    // 原生投放可以结束拖拽，实际移动仍取决于牌组树规则。
    drop: ({ id }, monitor) => {
      if (!monitor.didDrop() && enabled && drag?.canMove(id, parentId)) {
        void drag.move(id, parentId);
      }
    },
    collect: (monitor) => ({
      isDropTarget:
        enabled &&
        monitor.isOver({ shallow: true }) &&
        drag?.canMove(monitor.getItem().id, parentId) === true,
    }),
  });
}

function DeckTreeView({
  deckNodeTree,
  onMove,
  onSelect,
}: {
  deckNodeTree: DeckNodeTree;
  onMove: (tree: DeckNodeTree) => void;
  onSelect: (id: number | null) => void;
}) {
  const dndManager = useDragDropManager();
  const [moving, setMoving] = useState(false);
  const [moveError, setMoveError] = useState<string>();

  async function move(id: number, parentId: number | null) {
    setMoving(true);
    setMoveError(undefined);
    try {
      const deck = await unwrap(
        apiClient.PATCH('/deck/{id}/move', {
          params: { path: { id } },
          body: { parent_id: parentId },
        }),
      );
      onMove(deckNodeTree.withMovedDeck(deck));
    } catch (error) {
      setMoveError(error instanceof ApiError ? error.message : '无法移动牌组');
    } finally {
      setMoving(false);
    }
  }

  const drag = {
    moving,
    canMove: (id: number, parentId: number | null) =>
      !moving && deckNodeTree.canMove(id, parentId),
    move,
  };
  const divRef = useRef<HTMLDivElement>(null);
  const [height, setHeight] = useState(0);
  useEffect(() => {
    const divref = divRef.current;
    if (!divref) return;
    const observer = new ResizeObserver(([entry]) => {
      setHeight(entry.contentRect.height);
    });
    observer.observe(divref);
    return () => observer.disconnect();
  }, []);
  return (
    <DeckDragContext.Provider value={drag}>
      <div className="flex h-full min-h-0 flex-col">
        <DeckRootDrop>
          <div ref={divRef} className="min-h-0 flex-1">
            <Tree<DeckNode>
              dndManager={dndManager}
              aria-label="牌组列表"
              className="[scrollbar-width:auto] [scrollbar-color:auto]
          [&::-webkit-scrollbar]:size-2
          [&::-webkit-scrollbar-track]:bg-transparent
          [&::-webkit-scrollbar-thumb]:rounded-full
          [&::-webkit-scrollbar-thumb]:border-2
          [&::-webkit-scrollbar-thumb]:border-solid
          [&::-webkit-scrollbar-thumb]:border-transparent
          [&::-webkit-scrollbar-thumb]:bg-white/20
          [&::-webkit-scrollbar-thumb]:bg-clip-padding
          [&::-webkit-scrollbar-thumb:hover]:bg-white/35
          [&::-webkit-scrollbar-thumb:active]:bg-white/50
          [&::-webkit-scrollbar-corner]:bg-transparent
          [&::-webkit-scrollbar-button]:hidden"
              data={deckNodeTree.root}
              idAccessor={(deck) => String(deck.data.id)}
              childrenAccessor={(deck) => (deck.folder ? deck.children : null)}
              height={height}
              width="100%"
              rowHeight={32}
              paddingBottom={40}
              indent={8}
              rowClassName="rounded-md focus-visible:outline-none
        focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-white/20"
              onSelect={([node]) => onSelect(node?.data.data.id ?? null)}
              openByDefault
              disableMultiSelection
              disableDrag
              disableDrop
              disableEdit
              renderDragPreview={DeckDragPreview}
            >
              {DeckNodeRaw}
            </Tree>
          </div>
        </DeckRootDrop>
        {moving && (
          <p role="status" className="px-2 py-1 text-xs text-zinc-400">
            正在移动牌组…
          </p>
        )}
        {moveError && (
          <p role="alert" className="px-2 py-1 text-xs text-zinc-300">
            {moveError}
          </p>
        )}
      </div>
    </DeckDragContext.Provider>
  );
}

function DeckRootDrop({ children }: { children: React.ReactNode }) {
  const [{ isDropTarget }, dropRef] = useDeckDrop(null);
  const rootRef = React.useCallback(
    (element: HTMLDivElement | null) => {
      dropRef(element);
    },
    [dropRef],
  );
  return (
    <div ref={rootRef} className="relative flex min-h-0 flex-1 flex-col">
      {children}
      {isDropTarget && (
        <div className="pointer-events-none absolute inset-0 z-10 flex items-end justify-center rounded-md bg-white/5 pb-2 ring-1 ring-white/35 ring-inset">
          <span role="status" className="text-xs text-zinc-100">
            松手移至根目录
          </span>
        </div>
      )}
    </div>
  );
}

function DeckDragPreview() {
  const { item, offset } = useDragLayer((monitor) => ({
    item:
      monitor.getItemType() === DECK_DRAG_TYPE
        ? (monitor.getItem() as DraggedDeck)
        : null,
    offset: monitor.getClientOffset(),
  }));
  if (!item || !offset) return null;

  return createPortal(
    <div
      aria-hidden="true"
      data-deck-drag-preview=""
      className="pointer-events-none fixed top-0 left-0 z-50 flex max-w-64 items-center gap-2 rounded-md bg-zinc-800 px-2 py-1.5 font-app text-[13px] text-zinc-100 shadow-lg ring-1 ring-white/15"
      style={{
        transform: `translate3d(${offset.x + 10}px, ${offset.y + 10}px, 0)`,
      }}
    >
      <Icon className="size-3.5 shrink-0 text-zinc-300">
        {item.folder ? (
          <>
            <path d="M3 7V5a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7Z" />
            <path d="M3 9h18" />
          </>
        ) : (
          <>
            <rect x="5" y="5" width="15" height="16" rx="2" />
            <path d="M16 2H4a2 2 0 0 0-2 2v12" />
          </>
        )}
      </Icon>
      <span className="truncate">{item.name}</span>
    </div>,
    document.body,
  );
}

function DeckNodeRaw({ node, style }: NodeRendererProps<DeckNode>) {
  const isFolder = node.data.folder;
  const drag = useContext(DeckDragContext);
  const { id, name } = node.data.data;
  const [{ isDragging }, dragRef, previewRef] = useDrag<
    DraggedDeck,
    void,
    { isDragging: boolean }
  >({
    type: DECK_DRAG_TYPE,
    item: { id, name, folder: isFolder },
    canDrag: !drag?.moving,
    collect: (monitor) => ({ isDragging: monitor.isDragging() }),
  });
  const [{ isDropTarget }, dropRef] = useDeckDrop(id, isFolder);
  const rowRef = React.useCallback(
    (element: HTMLDivElement | null) => {
      dragRef(element);
      dropRef(element);
    },
    [dragRef, dropRef],
  );

  useEffect(() => {
    previewRef(getEmptyImage());
  }, [previewRef]);

  return (
    <div
      ref={rowRef}
      style={{ ...style, paddingLeft: (Number(style.paddingLeft) || 0) + 8 }}
      className={`group relative flex h-[30px] min-w-0 items-center gap-1 rounded-md pr-2
        font-app text-[13px] leading-none transition-colors motion-reduce:transition-none
        ${isDragging ? 'opacity-45' : ''}
        ${isDropTarget ? 'bg-white/15 text-zinc-100 ring-1 ring-inset ring-white/35' : node.isSelected ? 'bg-white/10 text-zinc-100 ring-1 ring-inset ring-white/10' : 'text-zinc-400 hover:bg-white/5 hover:text-zinc-200'}`}
    >
      {isFolder ? (
        <button
          type="button"
          className={`flex size-5 shrink-0 items-center justify-center rounded outline-none focus-visible:outline-2 focus-visible:outline-zinc-300 ${node.isSelected ? 'text-zinc-300' : 'text-zinc-500'}`}
          aria-label={node.isOpen ? '收起子牌组' : '展开子牌组'}
          aria-expanded={node.isOpen}
          onClick={(event) => {
            event.stopPropagation();
            node.toggle();
          }}
        >
          <Icon className="size-3.5">
            {node.isOpen ? (
              <>
                <path d="M3 10V5a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v2" />
                <path d="M3 10h18l-2 9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2l-1-7a2 2 0 0 1 1-2Z" />
              </>
            ) : (
              <>
                <path d="M3 7V5a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7Z" />
                <path d="M3 9h18" />
              </>
            )}
          </Icon>
        </button>
      ) : (
        <span className="flex size-5 shrink-0 items-center justify-center">
          <Icon
            className={`size-3.5 ${node.isSelected ? 'text-zinc-300' : 'text-zinc-500'}`}
          >
            <rect x="5" y="5" width="15" height="16" rx="2" />
            <path d="M16 2H4a2 2 0 0 0-2 2v12" />
          </Icon>
        </span>
      )}
      <span
        className={`min-w-0 flex-1 truncate pl-1 ${node.level === 0 ? 'font-medium' : 'font-normal'}`}
        title={node.data.data.name}
      >
        {node.data.data.name}
      </span>
      {isDropTarget && (
        <span
          aria-hidden="true"
          className="shrink-0 rounded bg-white/10 px-1 py-0.5 text-[10px] text-zinc-200"
        >
          移入
        </span>
      )}
    </div>
  );
}

const deckDateFormat = new Intl.DateTimeFormat('zh-CN', {
  dateStyle: 'medium',
  timeStyle: 'medium',
});

function DeckContent({
  selected,
  parentName,
}: {
  selected: DeckNode | undefined;
  parentName: string | undefined;
}) {
  const deckTreeContext = useContext(DeckContext);
  const isCollapsed = deckTreeContext?.isTreeCollapsed ?? false;
  const label = isCollapsed ? '展开牌组侧栏' : '收起牌组侧栏';

  return (
    <Panel className="flex flex-col">
      <div className="flex h-11 shrink-0 items-center border-b border-white/5 px-2">
        <button
          type="button"
          onClick={deckTreeContext?.toggleTree}
          aria-label={label}
          aria-expanded={!isCollapsed}
          aria-controls="deck-tree"
          title={label}
          className="inline-flex size-8 items-center justify-center rounded-md
            text-zinc-400 transition-colors hover:bg-white/8 hover:text-zinc-100
            active:bg-white/12 focus-visible:outline-2 focus-visible:outline-offset-2
            focus-visible:outline-zinc-400 motion-reduce:transition-none"
        >
          <Icon className="size-4.5">
            <rect x="3" y="4" width="18" height="16" rx="2.5" />
            <path d="M9 4v16" />
            <path d={isCollapsed ? 'm13 9 3 3-3 3' : 'm16 9-3 3 3 3'} />
          </Icon>
        </button>
        <h2 className="ml-2 text-xs font-medium text-zinc-300">牌组属性</h2>
      </div>
      <div className="min-h-0 flex-1 overflow-auto px-4 py-5 sm:px-6">
        {selected ? (
          <>
            <h3 className="mb-4 text-lg font-medium break-words text-zinc-100">
              {selected.data.name}
            </h3>
            <dl className="max-w-xl rounded-md border border-white/8 bg-white/[0.015]">
              {[
                ['牌组 ID', selected.data.id],
                ['类型', selected.folder ? '文件夹' : '普通牌组'],
                ['上级目录', parentName ?? selected.data.parent_id ?? '根目录'],
                ['学习配置 ID', selected.data.config_id],
                [
                  '创建时间',
                  deckDateFormat.format(selected.data.created_at * 1000),
                ],
                [
                  '更新时间',
                  deckDateFormat.format(selected.data.updated_at * 1000),
                ],
              ].map(([label, value]) => (
                <div
                  key={label}
                  className="px-3 py-2.5 text-sm not-last:border-b not-last:border-white/5 sm:grid sm:grid-cols-[7rem_minmax(0,1fr)] sm:gap-3"
                >
                  <dt className="text-zinc-400">{label}</dt>
                  <dd className="break-words text-zinc-200">{value}</dd>
                </div>
              ))}
            </dl>
          </>
        ) : (
          <p className="text-sm text-zinc-400">选择左侧牌组查看属性</p>
        )}
      </div>
    </Panel>
  );
}

type DeckNode =
  | {
      readonly folder: true;
      readonly data: Readonly<Omit<ApiDeck, 'folder'>>;
      readonly children: DeckNode[];
    }
  | {
      readonly folder: false;
      readonly data: Readonly<Omit<ApiDeck, 'folder'>>;
      readonly children?: never;
    };

class DeckNodeTree {
  private constructor(
    public root: DeckNode[],
    private nodes: ReadonlyMap<number, DeckNode>,
  ) {}

  getNode(id: number): DeckNode | undefined {
    return this.nodes.get(id);
  }

  canMove(id: number, parentId: number | null): boolean {
    const node = this.nodes.get(id);
    if (!node || (node.data.parent_id ?? null) === parentId) return false;
    if (parentId !== null && !this.nodes.get(parentId)?.folder) return false;

    for (let ancestor = parentId; ancestor !== null;) {
      if (ancestor === id) return false;
      ancestor = this.nodes.get(ancestor)?.data.parent_id ?? null;
    }
    return true;
  }

  withMovedDeck(deck: ApiDeck): DeckNodeTree {
    const decks = Array.from(this.nodes.values(), ({ data, folder }) =>
      data.id === deck.id ? deck : { ...data, folder },
    );
    // 同级顺序与后端一致，按 ID 排列。
    decks.sort((a, b) => a.id - b.id);
    return DeckNodeTree.buildTree(decks);
  }

  public static buildTree(decks: readonly ApiDeck[]): DeckNodeTree {
    const roots: DeckNode[] = [];
    const nodes = new Map<number, DeckNode>();

    // 先创建所有节点，不要求父节点排在子节点之前。
    for (const { folder, ...data } of decks) {
      nodes.set(
        data.id,
        folder ? { folder: true, data, children: [] } : { folder: false, data },
      );
    }

    // 数据合法性由后端保证，这里只组装父子关系。
    for (const node of nodes.values()) {
      const parentId = node.data.parent_id ?? null;
      if (parentId === null) {
        roots.push(node);
        continue;
      }
      const parent = nodes.get(parentId);
      if (parent?.folder) parent.children.push(node);
    }

    return new DeckNodeTree(roots, nodes);
  }
}

if (import.meta.vitest) {
  const { test, expect } = import.meta.vitest;

  function deckRecord(
    deck: Pick<ApiDeck, 'id' | 'name' | 'folder' | 'parent_id'> &
      Partial<ApiDeck>,
  ): ApiDeck {
    return { config_id: 1, created_at: 10, updated_at: 20, ...deck };
  }

  test('builds unordered records and preserves sibling order', () => {
    const records = [
      { id: 3, name: 'First deck', parent_id: 1, folder: false },
      { id: 2, name: 'Empty folder', parent_id: 1, folder: true },
      { id: 1, name: 'Root', parent_id: null, folder: true },
      { id: 4, name: 'Root deck', folder: false },
    ].map(deckRecord);
    const tree = DeckNodeTree.buildTree(records);
    expect(tree.root.map((node) => node.data.id)).toEqual([1, 4]);
    const root = tree.root[0];
    if (!root.folder) throw new Error('Expected folder');
    expect(root.children.map((node) => node.data.id)).toEqual([3, 2]);
    expect(root.children[0]).not.toHaveProperty('children');
    expect(root.children[1]).toMatchObject({ folder: true, children: [] });
    expect(root.data).not.toHaveProperty('folder');
    expect(records[0].folder).toBe(false);
  });

  test('accepts empty input', () => {
    expect(DeckNodeTree.buildTree([]).root).toEqual([]);
  });

  test('accepts only drops that change to a valid parent', () => {
    const tree = DeckNodeTree.buildTree(
      [
        { id: 1, name: 'Root', folder: true },
        { id: 2, name: 'Child folder', parent_id: 1, folder: true },
        { id: 3, name: 'Child deck', parent_id: 2, folder: false },
        { id: 4, name: 'Other folder', folder: true },
      ].map(deckRecord),
    );

    expect(tree.canMove(3, 4)).toBe(true);
    expect(tree.canMove(2, null)).toBe(true);
    expect(tree.canMove(2, 4)).toBe(true);
    expect(tree.canMove(2, 3)).toBe(false);
    expect(tree.canMove(2, 2)).toBe(false);
    expect(tree.canMove(1, 2)).toBe(false);
    expect(tree.canMove(2, 1)).toBe(false);
    expect(tree.canMove(1, null)).toBe(false);
  });

  test('updates the moved folder and keeps its descendants and sibling order', () => {
    const tree = DeckNodeTree.buildTree(
      [
        { id: 1, name: 'Destination', folder: true },
        { id: 5, name: 'Existing deck', parent_id: 1, folder: false },
        { id: 2, name: 'Moved folder', folder: true },
        { id: 3, name: 'Nested deck', parent_id: 2, folder: false },
      ].map(deckRecord),
    );
    const moved = tree.withMovedDeck(
      deckRecord({
        id: 2,
        name: 'Moved folder',
        parent_id: 1,
        folder: true,
        updated_at: 30,
      }),
    );

    expect(moved.getNode(2)?.data).toMatchObject({
      parent_id: 1,
      config_id: 1,
      created_at: 10,
      updated_at: 30,
    });
    expect(moved.root.map((node) => node.data.id)).toEqual([1]);
    const children = moved.root[0].children;
    expect(children?.map((node) => node.data.id)).toEqual([2, 5]);
    expect(children?.[0].children?.map((node) => node.data.id)).toEqual([3]);
  });
}
