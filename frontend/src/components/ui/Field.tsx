import { useId, type InputHTMLAttributes, type Ref, type SelectHTMLAttributes } from 'react';

/*
 * Native controls in the theme's style. For forms that use react-hook-form `register`,
 * and for the browser's own list, date and number behaviour.
 */

interface FieldProps {
  label: string;
  isLabelHidden?: boolean;
}

export function SelectField({
  label,
  isLabelHidden,
  id,
  className,
  ref,
  ...props
}: SelectHTMLAttributes<HTMLSelectElement> & FieldProps & { ref?: Ref<HTMLSelectElement> }) {
  const generated = useId();
  const fieldId = id ?? generated;
  return (
    <div className={`field ${className ?? ''}`}>
      <label htmlFor={fieldId} className={isLabelHidden ? 'sr-only' : 'field__label'}>
        {label}
      </label>
      <select id={fieldId} ref={ref} className="field__control" {...props} />
    </div>
  );
}

export function InputField({
  label,
  isLabelHidden,
  id,
  className,
  ref,
  ...props
}: InputHTMLAttributes<HTMLInputElement> & FieldProps & { ref?: Ref<HTMLInputElement> }) {
  const generated = useId();
  const fieldId = id ?? generated;
  return (
    <div className={`field ${className ?? ''}`}>
      <label htmlFor={fieldId} className={isLabelHidden ? 'sr-only' : 'field__label'}>
        {label}
      </label>
      <input id={fieldId} ref={ref} className="field__control" {...props} />
    </div>
  );
}
