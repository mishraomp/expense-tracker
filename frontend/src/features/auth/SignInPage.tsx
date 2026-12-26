import { useForm } from 'react-hook-form';
import { useAuthStore } from '@/stores/auth';

interface SignInForm {
  email: string;
  password: string;
}

export function SignInPage() {
  const signIn = useAuthStore((state) => state.signIn);
  const error = useAuthStore((state) => state.error);
  const { register, handleSubmit, resetField, setFocus, formState } = useForm<SignInForm>();
  const { errors, isSubmitting } = formState;

  const onSubmit = handleSubmit(async ({ email, password }) => {
    if (!(await signIn(email, password))) {
      resetField('password');
      setFocus('password');
    }
  });

  return (
    <main className="container min-vh-100 d-flex align-items-center justify-content-center py-4">
      <div className="card shadow-sm col-12 col-sm-9 col-md-7 col-lg-5 col-xl-4">
        <div className="card-body p-4">
          <h1 className="h4 mb-4">Sign in to Expense Tracker</h1>
          {error && (
            <div className="alert alert-danger" role="alert">
              {error}
            </div>
          )}
          <form onSubmit={onSubmit} noValidate>
            <div className="mb-3">
              <label htmlFor="sign-in-email" className="form-label">
                Email
              </label>
              <input
                id="sign-in-email"
                type="email"
                autoComplete="username"
                autoFocus
                className={`form-control ${errors.email ? 'is-invalid' : ''}`}
                aria-invalid={!!errors.email}
                aria-describedby={errors.email ? 'sign-in-email-error' : undefined}
                {...register('email', { required: 'Enter your email' })}
              />
              {errors.email && (
                <div id="sign-in-email-error" className="invalid-feedback">
                  {errors.email.message}
                </div>
              )}
            </div>
            <div className="mb-4">
              <label htmlFor="sign-in-password" className="form-label">
                Password
              </label>
              <input
                id="sign-in-password"
                type="password"
                autoComplete="current-password"
                className={`form-control ${errors.password ? 'is-invalid' : ''}`}
                aria-invalid={!!errors.password}
                aria-describedby={errors.password ? 'sign-in-password-error' : undefined}
                {...register('password', { required: 'Enter your password' })}
              />
              {errors.password && (
                <div id="sign-in-password-error" className="invalid-feedback">
                  {errors.password.message}
                </div>
              )}
            </div>
            <button type="submit" className="btn btn-primary w-100" disabled={isSubmitting}>
              {isSubmitting ? 'Signing in...' : 'Sign in'}
            </button>
          </form>
        </div>
      </div>
    </main>
  );
}
