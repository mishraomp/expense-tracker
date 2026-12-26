import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { AuthGuard } from '@/components/layout';
import { useAuthStore } from '@/stores/auth';

const page = () => render(<AuthGuard>Private page</AuthGuard>);

describe('sign-in page', () => {
  beforeEach(() => {
    useAuthStore.setState({ isInitialized: true, isAuthenticated: false, error: null });
  });

  it('shows the page after a correct sign-in', async () => {
    const signIn = vi.fn(async () => {
      useAuthStore.setState({ isAuthenticated: true });
      return true;
    });
    useAuthStore.setState({ signIn });
    page();
    expect(screen.queryByText('Private page')).not.toBeInTheDocument();
    await userEvent.type(screen.getByLabelText('Email'), 'user@example.com');
    await userEvent.type(screen.getByLabelText('Password'), 'some password{Enter}');
    expect(signIn).toHaveBeenCalledWith('user@example.com', 'some password');
    expect(await screen.findByText('Private page')).toBeInTheDocument();
  });

  it('shows the error, keeps the email and empties the password', async () => {
    useAuthStore.setState({
      signIn: async () => {
        useAuthStore.setState({ error: 'Wrong email or password' });
        return false;
      },
    });
    page();
    await userEvent.type(screen.getByLabelText('Email'), 'user@example.com');
    await userEvent.type(screen.getByLabelText('Password'), 'wrong');
    await userEvent.click(screen.getByRole('button', { name: 'Sign in' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Wrong email or password');
    expect(screen.getByLabelText('Email')).toHaveValue('user@example.com');
    await waitFor(() => expect(screen.getByLabelText('Password')).toHaveValue(''));
    expect(screen.getByLabelText('Password')).toHaveFocus();
  });

  it('asks for both fields', async () => {
    const signIn = vi.fn();
    useAuthStore.setState({ signIn });
    page();
    await userEvent.click(screen.getByRole('button', { name: 'Sign in' }));
    expect(await screen.findByText('Enter your password')).toBeInTheDocument();
    expect(screen.getByLabelText('Email')).toHaveAccessibleDescription('Enter your email');
    expect(signIn).not.toHaveBeenCalled();
  });
});
