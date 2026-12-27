import { useState } from 'react';
import {
  useSubcategories,
  useCreateSubcategory,
  useDeleteSubcategory,
  useUpdateSubcategory,
} from '../api/subcategoryApi';
import type { Category } from '../types/expense.types';

interface SubcategoryManagerProps {
  category: Category;
}

export default function SubcategoryManager({ category }: SubcategoryManagerProps) {
  const { data: subcategories, isLoading } = useSubcategories(category.id);
  const create = useCreateSubcategory();
  const del = useDeleteSubcategory();
  const upd = useUpdateSubcategory();
  const [name, setName] = useState('');
  const [isAdding, setIsAdding] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingName, setEditingName] = useState('');

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    try {
      await create.mutateAsync({ name: name.trim(), categoryId: category.id });
      setName('');
      setIsAdding(false);
    } catch (err) {
      console.error('Failed to create subcategory:', err);
    }
  };

  const handleStartEdit = (id: string, currentName: string) => {
    setEditingId(id);
    setEditingName(currentName);
  };

  const handleSaveEdit = async () => {
    if (!editingId) return;
    const trimmed = editingName.trim();
    if (!trimmed) return;
    try {
      await upd.mutateAsync({ id: editingId, data: { name: trimmed } });
      setEditingId(null);
      setEditingName('');
    } catch (err) {
      console.error('Failed to rename subcategory:', err);
    }
  };

  const handleDelete = async (id: string, subcatName: string) => {
    if (
      !confirm(`Delete subcategory "${subcatName}"? This also deletes its budgets for every year.`)
    )
      return;
    try {
      await del.mutateAsync({ id, categoryId: category.id });
    } catch (err) {
      // The API refuses to delete a subcategory that expenses use
      const message = (err as { response?: { data?: { message?: string } } }).response?.data
        ?.message;
      alert(message ?? 'Failed to delete subcategory');
    }
  };

  return (
    <div className="mt-3">
      <div className="d-flex justify-content-between align-items-center mb-2">
        <h6 className="mb-0 text-muted">Subcategories</h6>
        <button className="btn btn-sm btn-outline-primary" onClick={() => setIsAdding(!isAdding)}>
          {isAdding ? 'Cancel' : '+ Add Subcategory'}
        </button>
      </div>

      {isAdding && (
        <form onSubmit={handleCreate} className="mb-3">
          <div className="input-group input-group-sm mb-2">
            <input
              type="text"
              className="form-control"
              placeholder="Subcategory name"
              value={name}
              onChange={(e) => setName(e.target.value)}
              maxLength={100}
              autoFocus
            />
            <button type="submit" className="btn btn-primary" disabled={create.isPending}>
              {create.isPending ? 'Adding...' : 'Add'}
            </button>
          </div>
          {create.isError && (
            <div className="text-danger small mt-1">Failed to create subcategory</div>
          )}
        </form>
      )}

      {isLoading && (
        <div className="text-muted small">
          <span className="spinner-border spinner-border-sm me-2" />
          Loading subcategories...
        </div>
      )}

      {!isLoading && subcategories && subcategories.length > 0 && (
        <ul className="list-group list-group-sm">
          {subcategories.map((sub) => (
            <li
              key={sub.id}
              className="list-group-item list-group-item-sm d-flex justify-content-between align-items-center py-1 px-2"
            >
              <div className="d-flex align-items-center gap-2 flex-grow-1">
                {editingId === sub.id ? (
                  <div className="w-100">
                    <input
                      className="form-control form-control-sm mb-1"
                      placeholder="Name"
                      value={editingName}
                      onChange={(e) => setEditingName(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') handleSaveEdit();
                        if (e.key === 'Escape') setEditingId(null);
                      }}
                      autoFocus
                    />
                  </div>
                ) : (
                  <span className="small">{sub.name}</span>
                )}
              </div>
              <div className="btn-group btn-group-sm">
                {editingId === sub.id ? (
                  <>
                    <button
                      className="btn btn-outline-primary"
                      onClick={handleSaveEdit}
                      disabled={upd.isPending}
                    >
                      Save
                    </button>
                    <button
                      className="btn btn-outline-secondary"
                      onClick={() => setEditingId(null)}
                    >
                      Cancel
                    </button>
                  </>
                ) : (
                  <>
                    <button
                      className="btn btn-outline-secondary"
                      onClick={() => handleStartEdit(sub.id, sub.name)}
                    >
                      Rename
                    </button>
                    <button
                      className="btn btn-outline-danger"
                      onClick={() => handleDelete(sub.id, sub.name)}
                      disabled={del.isPending}
                    >
                      Delete
                    </button>
                  </>
                )}
              </div>
            </li>
          ))}
        </ul>
      )}

      {!isLoading && subcategories && subcategories.length === 0 && !isAdding && (
        <p className="text-muted small mb-0">No subcategories yet</p>
      )}
    </div>
  );
}
