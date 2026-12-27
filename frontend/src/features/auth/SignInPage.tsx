import { Controller, useForm } from 'react-hook-form';
import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { Card } from '@astryxdesign/core/Card';
import { Center } from '@astryxdesign/core/Center';
import { Heading } from '@astryxdesign/core/Heading';
import { VStack } from '@astryxdesign/core/Stack';
import { TextInput } from '@astryxdesign/core/TextInput';
import { useAuthStore } from '@/stores/auth';

interface SignInForm {
  email: string;
  password: string;
}

export function SignInPage() {
  const signIn = useAuthStore((state) => state.signIn);
  const error = useAuthStore((state) => state.error);
  const { control, handleSubmit, resetField, setFocus, formState } = useForm<SignInForm>({
    defaultValues: { email: '', password: '' },
  });
  const { errors, isSubmitting } = formState;

  const onSubmit = handleSubmit(async ({ email, password }) => {
    if (!(await signIn(email, password))) {
      resetField('password');
      setFocus('password');
    }
  });

  return (
    <Center height="100dvh">
      <main className="sign-in">
        <Card padding={6}>
          <VStack gap={4}>
            <Heading level={1}>Sign in to Expense Tracker</Heading>
            {error && <Banner role="alert" status="error" title={error} />}
            <form onSubmit={onSubmit} noValidate>
              <VStack gap={4}>
                <Controller
                  name="email"
                  control={control}
                  rules={{ required: 'Enter your email' }}
                  render={({ field }) => (
                    <TextInput
                      ref={field.ref}
                      label="Email"
                      type="email"
                      autoComplete="username"
                      hasAutoFocus
                      value={field.value}
                      onChange={field.onChange}
                      status={
                        errors.email ? { type: 'error', message: errors.email.message } : undefined
                      }
                    />
                  )}
                />
                <Controller
                  name="password"
                  control={control}
                  rules={{ required: 'Enter your password' }}
                  render={({ field }) => (
                    <TextInput
                      ref={field.ref}
                      label="Password"
                      type="password"
                      autoComplete="current-password"
                      value={field.value}
                      onChange={field.onChange}
                      status={
                        errors.password
                          ? { type: 'error', message: errors.password.message }
                          : undefined
                      }
                    />
                  )}
                />
                <Button
                  type="submit"
                  variant="primary"
                  label={isSubmitting ? 'Signing in...' : 'Sign in'}
                  isDisabled={isSubmitting}
                />
              </VStack>
            </form>
          </VStack>
        </Card>
      </main>
    </Center>
  );
}
